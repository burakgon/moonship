import MoonshipBridge
import SwiftUI

/// One chat as the app shows it: the session on the computer's Bridge, kept
/// connected while the tab exists, and its items laid out in rows.
@MainActor @Observable
final class ChatFeed {
    let terminal: TerminalID
    /// Who draws by them is told of every change but one: that more words came to what is said
    /// or printed now. That is so many times a second, and changes nothing else (`grown`).
    private(set) var items: [ChatItem] {
        get {
            access(keyPath: \.items)
            return held
        }
        set { withMutation(keyPath: \.items) { held = newValue } }
    }
    @ObservationIgnored private var held: [ChatItem] = []
    /// How often such words came. Who shows an item while it grows reads it by `item(_:)`.
    private(set) var grown = 0
    /// The messages a note over them says who sent (0.29).
    private(set) var named: Set<String> = []
    private(set) var state: ChatState?
    /// Told as it goes on in its agent's own program, or as a chat again: another view of its Terminal is in sight then.
    @ObservationIgnored var onForm: (() -> Void)?
    @ObservationIgnored private var form: String?
    /// What stands over the field: the list of what the agent does, and what works by itself.
    private(set) var todos: ChatTodoList?
    private(set) var byItself = ChatByItself()
    /// The steps it is of, and whether each of them has its row in sight, as the list says.
    @ObservationIgnored private(set) var atWork = Set<String>()
    var seesByItself = false
    /// How the chat stands, and since when its turn runs: told on only as that changes.
    private(set) var phase = ""
    private(set) var workingSince: Double?
    private(set) var hello: ChatHello?
    private(set) var ready = false
    private(set) var more = true
    /// Where the part held without a gap up to the end begins (`ChatSession.floor`).
    private(set) var floor: Double?
    /// Where it began when the conversation was first here whole. Of a turn that ran
    /// by then, what is older goes in over its cell, in rows of their own.
    private(set) var began: Double?
    /// Whether its end is followed, or where somebody reads.
    @ObservationIgnored let stand = ChatStand()
    /// Why the chat can't be read now, in words.
    private(set) var problem: String?
    /// Turns a person opened, and folded rows of steps they opened.
    var opened = Set<String>() { didSet { if opened != oldValue { complete() } } }
    /// The turns that stand folded until all of them is here (0.48), each with the
    /// number of its steps, 0 where nobody told it: the rest of one is asked for once
    /// it is opened.
    private(set) var left: [String: Int] = [:]
    /// Those among them that were not told so: they ran as the conversation came here,
    /// and what of them is older is missing.
    @ObservationIgnored private var cut = Set<String>()
    /// Those told so that stood open before, and stay so: their rest comes into them.
    @ObservationIgnored private var openBefore = Set<String>()
    /// What is said of those that were opened: that the rest is coming, or did not.
    private(set) var rests: [String: Rest] = [:]
    enum Rest: Equatable { case coming, failed }
    /// The one that is asked for, with those that are one with it, and whether it takes long enough to say so.
    @ObservationIgnored private var asks: (turns: [String], slow: Bool)?
    /// What is to be seen of one once all of it is here.
    @ObservationIgnored private var sights: [String: (ChatItem) -> Bool] = [:]
    /// Since when each step that goes on does, by its computer's clock, where it does not
    /// say so itself: as the line of what its agent does now told it, else since this
    /// phone saw it begin.
    @ObservationIgnored private var seen: [String: Double] = [:]
    /// Answers this device gave that came second: "MacBook answered it already."
    var said: [String: String] = [:]
    /// Why an answer did not go, by the card that still waits for one.
    var refused: [String: String] = [:]
    /// What stands in the composer: the conversation's own.
    var writing = ChatWriting()
    /// What is being written in the composer. Set from elsewhere it is a
    /// message of its own; what the person types comes through `write`.
    var draft: String {
        get { writing.text }
        set {
            if newValue != writing.text {
                (writing.card, writing.isLine) = (nil, false)
                // Where one was in other words says nothing of these: one goes on at their end.
                caret = nil
            }
            writing.text = newValue
        }
    }
    /// Files chosen here, to go with the words.
    var attached: [Attachment] {
        get { writing.attached }
        set { writing.attached = newValue }
    }
    /// How many more are being read: the words wait for them.
    private(set) var reading = 0
    /// Those that could not be read, and may be tried again.
    var unread: [UnreadFile] = []
    /// The message that goes once they are read (`ChatHeldSend`).
    var heldSend: ChatHeldSend?
    /// How much of a message's files is at the computer, by its key.
    var sentParts: [String: Double] = [:]
    private var reads = UUID()
    /// The cards an answer from here is on its way to.
    var answering: Set<String> = []
    /// What stayed behind of its project on another computer, and is brought from this phone.
    @ObservationIgnored let bringing = ChatBringing()
    /// What the steps opened here hold, as far as their computer was asked for it.
    @ObservationIgnored let inside: ChatInside
    /// Quotes and files of the conversation's draft, from a window.
    var extras: ChatDraftExtras {
        get { writing.extras }
        set { writing.extras = newValue }
    }
    /// A waiting message being changed in the field.
    var editing: ChatEditing? {
        get { writing.editing }
        set { writing.editing = newValue }
    }
    /// The one whose leaving the queue is asked for now.
    @ObservationIgnored var leaving: String?
    @ObservationIgnored var tellDraft: Task<Void, Never>?
    /// Whether the chat is being told a draft, and the last one it told.
    @ObservationIgnored var saying = false
    @ObservationIgnored var heard: ChatDraft?
    /// Full Access was asked once in this chat: asked no more while it is open.
    @ObservationIgnored var fullAccessAsked = false
    /// What a going back put in the field, which Undo takes away.
    @ObservationIgnored var rewound: ChatShared?
    /// The message it was to go back to as the line broke (`wentBack`).
    @ObservationIgnored var goingBack: ChatItem?
    /// Messages that a stop or a press asked for back, while nothing was heard of it (0.55), and
    /// those a press asked for that has no answer yet.
    @ObservationIgnored var comingBack: [ChatItem] = []
    var takingUp = Set<String>()
    /// A sheet of the chat the phone opens: a panel, the card about it,
    /// what runs, another agent to go on with.
    var sheet: ChatSheet?
    /// A message asked about before going back to it.
    var rewinding: ChatItem?
    /// The file that the agent in the Terminal gets before it can go back
    /// there, while that is asked about.
    var settingUp: String?
    /// When the Terminal's program last had another conversation to show by
    /// a chat (`changesThere`).
    @ObservationIgnored var changed: ContinuousClock.Instant?
    /// The files that `typed` may mean, those first that were opened lately on this device
    /// and those the conversation is about.
    func files(named typed: String, opened: OpenedFiles) -> [ChatFiles.Near] {
        guard let paths else { return [] }
        if let offered, offered.typed == typed, offered.of == paths.id { return offered.rows }
        let rows = paths.near(typed, lately: opened.from(hello?.folder ?? "") + Self.used(in: items))
        offered = (typed, paths.id, rows)
        return rows
    }

    /// Messages written here that the chat hasn't taken yet.
    var outbox: [ChatOutbox.Entry] { writing.outbox }
    /// The last of them on its way: the next goes after it.
    @ObservationIgnored var delivery: Task<Void, Never>?
    /// Why the last message wasn't taken, in the chat's words.
    var problemWithSend: String?
    /// The answer of it that is read aloud, or that one could not be.
    var aloud: AloudReading?
    var aloudFailed: AloudLost?
    /// The turn whose page of the browser, or whose device, was put away, small as it stood over the chat.
    var littleGone: String?
    /// The device that is seen there now.
    var littleScreen: LittleScreen.Seen?
    /// What came of the last Stop.
    var stopping = ChatStopping()
    /// The field has all of the chat's height, for a long text.
    var writesFull = false
    /// When the field's Send was pressed last, until the chat has said what came of that, and how
    /// often it took what was sent: the keyboard goes down then (`tookIt`).
    @ObservationIgnored var sentOff: ContinuousClock.Instant?
    private(set) var went = 0
    /// Messages that were just taken out of those that wait, or dismissed, and what is
    /// asked about one now (`ChatTaken`).
    var taken = ChatTaken()
    /// When others waited than before, and when what stands under a message was pressed last.
    @ObservationIgnored var queueMoved: ContinuousClock.Instant?
    @ObservationIgnored var pressedBelow: ContinuousClock.Instant?
    /// The note that is written on a plan, kept with every change (`ChatPlans`).
    var noting: PlanNote? {
        didSet { if let noting, noting != oldValue { writing.plans.type(noting) } }
    }
    /// What is known of the cards that notes on plans wait for.
    @ObservationIgnored var looked = PlansLooked()
    /// What was chosen and written for the agent's questions (0.31): kept
    /// with the conversation on this phone, so that leaving the chat, the
    /// background and a reconnect lose none of it.
    var questions = QuestionBook() { didSet { keepQuestions() } }
    /// A question the agent no longer tells, in sight for a moment.
    var lingering: ChatItem?
    /// The messages that wait and were opened to be read where they stand.
    var openWaiting = Set<String>()
    /// The card that has stood over the field for a moment (`stand`), and
    /// takes a press: until then one was meant for what stood in its place.
    var stood: String?
    /// The question the person folded to a line by its arrow: the field is
    /// for a message meanwhile. Of this phone alone, and of no other question.
    var foldedAsk: String?
    /// The next question comes once the choice for this one was seen.
    @ObservationIgnored var goingOn: Task<Void, Never>?
    /// When a choice was pressed last.
    @ObservationIgnored var chose: ContinuousClock.Instant?
    /// What was pressed on a card, by its `stand`, while somebody talks: it waits for their last words.
    var pressed: String?
    @ObservationIgnored private var lingerEnd: Task<Void, Never>?
    /// The one it asked last, as it was told.
    @ObservationIgnored private var askedLast: ChatItem?
    /// What the field says of words that were put in it: a question that
    /// went left them, or a conversation its Terminal showed before. And of
    /// a message sent from it that waits behind a card.
    var fieldNote: String?
    /// What is typed on the cards that ask for a key.
    let keys = ChatKeys()
    /// What was done here of what waits elsewhere, and of what Helpers ask.
    let around = ChatAroundHere()
    let family = ChatFamily()
    /// A link that was chosen in the menu of one that a finger was held on.
    var linkChosen: ChatLinkChosen?
    let onward = ChatMoving()
    /// Another agent is about to go on here, once its person has said what may end by that.
    var handing: ChatHandOver?
    /// The agent's own commands and the files of its folder, once they were
    /// asked for: those of the conversation that is here.
    var commands = [ChatCommand]()
    /// They were told: an agent may have none.
    @ObservationIgnored var commandsRead = false
    var paths: ChatFiles?
    /// What "@" offers for a word: as it is while that stands there, whatever the agent
    /// opens meanwhile.
    @ObservationIgnored private var offered: (typed: String, of: UUID, rows: [ChatFiles.Near])?
    /// Who reads them now: each "@" has them read anew.
    var pathsReader: UUID?
    /// The last who did got no answer.
    var pathsFailed = false
    @ObservationIgnored private var questionsKey: String?
    /// The conversation for which what this phone kept was sent again.
    @ObservationIgnored var resumed: String?
    /// Its Terminal is gone.
    @ObservationIgnored var ended = false
    /// The computer the Terminal is on.
    @ObservationIgnored let home: UUID?
    /// The agent's name, as the chat's hello gives it: "Claude Code".
    var agentName: String { hello.map(\.name).flatMap { $0.isEmpty ? nil : $0 } ?? String(localized: "The agent") }
    /// The Terminal holds no conversation to show any more: a followed one
    /// ended, or its Terminal shows none.
    private(set) var gone = false
    /// Whether the computer still names the conversation that is followed
    /// here; none for a chat of its own.
    @ObservationIgnored var followed: () -> Bool? = { nil }
    /// How often in a row the computer said that there is none while its list names it.
    /// One that has much to do needs longer to begin to follow a conversation than it
    /// waits for that: said a few times, it is believed.
    @ObservationIgnored private var denied = 0
    private static let late = 4
    /// Shows the Terminal in place of a followed conversation: what the feed
    /// can't show is answered there.
    @ObservationIgnored var showTerminal: () -> Void = {}

    /// The copy of it that this phone keeps, and whether that is what stands here.
    @ObservationIgnored let keeping = ChatKeeping()
    /// Its computer is there to open the chat on.
    var reaches: Bool { outer?.reaches ?? (bridge != nil) }
    /// A finger moves its list, or that glides on from one.
    @ObservationIgnored var isScrolled = false
    /// Somebody reads on in it: the head of its page is out of the way (`ChatHead`).
    var readsOn = false

    /// The pictures of the conversation, as far as they are on this phone.
    @ObservationIgnored let shelf: ChatShelf
    /// The one that was pressed, until it is shown.
    var looking: ChatPicture?
    /// The files of its computer that it brought to this phone.
    @ObservationIgnored let fetched = ChatFetched()
    /// The films and sounds of it, and the one that plays.
    @ObservationIgnored private(set) lazy var plays = ChatPlays(session)
    /// The run whose output is open in What Ran: where a Duo folds or opens,
    /// another view of that sheet shows it on.
    var ranPath: [ChatRan.Run] = []
    /// Where the chat goes, until the list has brought it there: a turn from its head on, or an
    /// item. `middle`: one that was looked for, which is to stand in the middle of the view.
    struct Sought: Equatable {
        let id: String
        var middle = false
    }
    var sought: Sought?
    /// The item it went to last, which says where in its row it is, and the ring about it.
    var aim: String?
    var landed: ChatLanded?
    /// What is looked for in the conversation, while Find is open, and the words of that which
    /// light up in the item it is at.
    var finding: ChatFinding?
    var lights: ChatLights?
    /// What it opened for that item, which folds again as it goes on to another.
    @ObservationIgnored var foundOpen = Set<String>()
    /// Words that are on their way here from the prompt of its Terminal.
    var moving: String?

    @ObservationIgnored private var openSteps = false
    @ObservationIgnored let session: ChatSession
    /// What lies in a step of another is a conversation of its own (`ChatHelperPage`): in which step, of which.
    @ObservationIgnored let within: ChatWithin?
    @ObservationIgnored private(set) weak var outer: ChatFeed?
    /// Those that were opened of this one, the last of them last.
    @ObservationIgnored var inner = [(place: ChatWithin, feed: ChatFeed)]()
    /// So many pages show this one of them.
    @ObservationIgnored var lookers = 0
    /// Its step, with all that was told of it.
    private(set) var work: ChatItem?
    /// Every sub-agent the conversation had, once its program was asked for them (`bringAgents`).
    private(set) var agents: [ChatItem]?
    /// Leads to what lies in a step from where this one is shown.
    @ObservationIgnored var leads: ((WorkPage) -> Void)?
    @ObservationIgnored private weak var bridge: Bridge?
    @ObservationIgnored private var retry: Task<Void, Never>?
    private(set) var paging = false

    init(terminal: TerminalID, home: UUID? = nil) {
        self.terminal = terminal
        self.home = home
        within = nil
        inside = ChatInside()
        #if DEBUG
            // Pictures: -MoonshipTestOpenSteps opens every step as it comes.
            openSteps = ProcessInfo.processInfo.arguments.contains("-MoonshipTestOpenSteps")
        #endif
        let session = ChatSession(terminal: terminal, app: "iphone " + Diagnostics.version, by: UIDevice.current.name)
        self.session = session
        shelf = ChatShelf { picture, from in
            let answer = try await session.request(["do": "picture", "id": picture.item, "n": picture.n, "from": from])
            guard let data = answer["data"]?.string.flatMap({ Data(base64Encoded: $0) }) else {
                throw ChatFailure.malformed
            }
            return (data, answer["bytes"]?.int ?? 0, answer["type"]?.string ?? "")
        }
        bringing.tell = { try await session.request($0) }
        listens()
        session.onFailure = { [weak self] error in self?.lost(error) }
    }

    /// The conversation of what lies in a step of `outer`: over that one's session, with its pictures and what was read
    /// of its steps. All of it stands open.
    init(_ place: ChatWithin, of outer: ChatFeed) {
        (terminal, home, within) = (outer.terminal, outer.home, place)
        (shelf, inside, session) = (outer.shelf, outer.inside, outer.session.inside(place))
        self.outer = outer
        opened = [place.step]
        shows = Self.shows(in: place)
        stand.opensAtLast = false
        listens()
        sync()
    }

    private func listens() {
        session.onChange = { [weak self] in self?.sync() }
        session.onGrowth = { [weak self] in self?.grew($0) }
        NotificationCenter.default.addObserver(forName: ChatShows.changed, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.shows = Self.shows(in: self.within)
                self.hides = ChatHides.current
                self.complete()
            }
        }
    }

    /// As its person chose for every chat. Who opens what a sub-agent did wants to see that, also where the messages
    /// alone are shown.
    private static func shows(in within: ChatWithin?) -> ChatShows {
        within != nil && ChatShows.current.saidOnly ? .hide : ChatShows.current
    }

    /// Follows the computer's Bridge: a new one after a reconnection opens
    /// the chat again, with what was held.
    func attach(_ bridge: Bridge?) {
        guard bridge !== self.bridge else { return }
        self.bridge = bridge
        // What came meanwhile is known once the chat is told anew.
        leftOff.told(items, ready: false)
        retry?.cancel()
        guard bridge != nil else {
            // A computer that is disconnected by hand ends no stream first.
            session.disconnect()
            ready = false
            keeping.told(self)
            pagesGo()
            return
        }
        begins()
    }

    /// Opens the chat on the computer's Bridge, once the copy of it was read that this phone has: only what
    /// changed since is asked for then.
    func begins() {
        guard let bridge else { return }
        guard let reading = keeping.reading else { return open(on: bridge) }
        Task { [weak self] in
            await reading.value
            if let self, bridge === self.bridge { open(on: bridge) }
        }
    }

    private func open(on bridge: Bridge) {
        (problem, gone, denied) = (nil, false, 0)
        connect(bridge)
    }

    /// Its computer has not greeted yet, and there was no stream to be had.
    @ObservationIgnored private var isEarly = false

    /// As the app starts the chat in front is there before its computer has greeted: it opens as that
    /// tells what is open there (`greeted`), and is tried again until then. What is said of a copy is said
    /// meanwhile, too.
    private func connect(_ bridge: Bridge) {
        retry?.cancel()
        do {
            try session.connect(bridge)
            isEarly = false
        } catch {
            isEarly = true
            again()
        }
        if !ready { keeping.waits(for: self) }
    }

    /// Its computer has told what is open there.
    func greeted() { if isEarly, let bridge, bridge.ready { connect(bridge) } }

    /// Opens it again after a moment.
    private func again() {
        retry?.cancel()
        retry = Task { [weak self] in
            try? await Task.sleep(for: .seconds(1))
            guard !Task.isCancelled, let self, let bridge = self.bridge else { return }
            connect(bridge)
        }
    }

    func detach() {
        retry?.cancel()
        session.disconnect()
        bridge = nil
    }

    /// Older items, once, while some may exist.
    @discardableResult func loadOlder() -> Bool {
        guard more, !paging, ready else { return false }
        paging = true
        Task {
            defer { paging = false }
            try? await session.older()
            sync()
        }
        return true
    }

    /// Whether an item has no place in the chat yet: it is from before the part that is here,
    /// and at most a step that is counted until its page comes.
    func far(_ id: String) -> Bool {
        more && !Self.whole(items, more: more, floor: floor).contains { $0.id == id }
    }

    @ObservationIgnored private var reaching: Task<Void, Never>?

    /// Asks for older items until one that is `far`, or the `turn` it is in, has its place, and
    /// goes there then.
    func reach(_ id: String, in turn: String? = nil, _ goes: @escaping @MainActor (ChatItem) -> Void) {
        stays()
        paging = true
        reaching = Task {
            while !Task.isCancelled, far(turn ?? id), (try? await session.older(count: 200)) != nil { sync() }
            guard !Task.isCancelled else { return }
            // It ended, in a turn that is told folded: all of that comes first.
            if let turn = turn ?? items.first(where: { $0.id == id && $0.state != "doing" })?.turn, lacks(turn) {
                try? await session.whole(turn: turn)
            }
            guard !Task.isCancelled else { return }
            stays()
            if !far(id), let item = items.first(where: { $0.id == id }) {
                goes(item)
            } else if let turn, !far(turn) {
                // It is not told by itself: where it was is.
                sought = .init(id: turn)
            }
        }
    }

    @ObservationIgnored private var bringsOwnNow = false

    /// The last message of its person is from before the part that is here: the chat's program says which
    /// that is, and what is between comes. Nobody waits longer for it than a moment.
    func bringsOwn() {
        guard !bringsOwnNow else { return }
        guard more, hello?.find == true else { return stand.opensAtEnd() }
        bringsOwnNow = true
        let late = Task { [weak self] in
            try? await Task.sleep(for: .seconds(3))
            guard !Task.isCancelled, let self, stand.opens else { return }
            stays()
            stand.opensAtEnd()
        }
        Task { [weak self] in
            let told = try? await self?.session.request(["do": "find", "of": "user"], again: false)
            // A scheduled task's are among them.
            for one in (told?["found"]?.array ?? []).compactMap(ChatFinding.Found.init) {
                guard let self, stand.opens, !items.contains(where: { $0.own && !far($0.id) }) else { break }
                reach(one.id) { _ in }
                await reaching?.value
            }
            late.cancel()
            guard let self else { return }
            bringsOwnNow = false
            if !items.contains(where: \.own) { stand.opensAtEnd() }
        }
    }

    /// Whoever goes on by themself meanwhile is taken nowhere any more.
    func stays() {
        guard let reaching else { return }
        reaching.cancel()
        self.reaching = nil
        paging = false
    }

    /// An answer did not count: a card that still stands says why, one
    /// answered meanwhile says by whom.
    func refuse(_ id: String, _ words: String) {
        if session.items.first(where: { $0.id == id })?.state == "open" { refused[id] = words } else { said[id] = words }
    }

    /// The oldest card that asks now.
    var asked: ChatItem? {
        state?.asks.lazy.compactMap { id in self.items.first { $0.id == id && $0.state == "open" } }.first
    }

    /// "1 of 3" beside the title of the card in front, while more of them ask.
    var cards: String? {
        let asks = state?.asks ?? []
        let count = asks.count < 2 ? 0 : asks.count { id in items.contains { $0.id == id && $0.state == "open" } }
        return count > 1 ? String(localized: "\(1) of \(count)") : nil
    }

    /// A page put words into the field that wait to be gone on with: the chat
    /// takes the keyboard.
    var goesOn = false
    /// Where the field's words are written, and what is marked there; nil before it had the keyboard.
    var caret: TextSelection?
    /// Talking into the field.
    @ObservationIgnored private(set) lazy var talk = Talk(into: self)

    /// The chat has what was sent by the field's Send: nobody needs the keyboard now, but where
    /// more was written meanwhile. One that was long on its way leaves it as it is.
    func tookIt() {
        guard let sent = sentOff else { return }
        sentOff = nil
        if .now - sent < .seconds(5), !writing.holdsWords { went += 1 }
    }

    /// What the person types in the field: begun under a card, it is written
    /// for that card. The computer is told a moment after.
    func write(_ words: String) {
        write(words, under: card)
        writtenOverChoice()
    }

    /// `front`: the card that stood over the empty field as the words were begun.
    func write(_ words: String, under front: String?) {
        let isLine = staysLine(words)
        var card = ChatAsk.card(for: words, over: draft, written: writing.card, front: front)
        // Where a card takes files, words are for whatever the files beside them are for.
        if !attached.isEmpty, ChatAsk.takesMore(taking) { card = writing.card }
        draft = words
        (writing.card, writing.isLine) = (card, isLine)
        if ChatAsk.words(words) == nil || fieldNote == ChatWriting.queued { fieldNote = nil }
        if ChatAsk.words(words) == nil { writing.missing = [] }
        typed()
    }

    /// The field's words where they are for the card that asks: an
    /// approval's no with what to do instead, a question's answer of one's
    /// own. With a file or a quote they are a message, as those of one being
    /// changed; and a command is no reason for a no.
    var instead: String? {
        guard let taking, let card = writing.card, card == ChatAsk.takes(taking, question: given(taking).index),
            attached.isEmpty && reading == 0 || ChatAsk.takesMore(taking), extras.empty, editing == nil,
            ChatAsk.no(taking) == nil || !ChatSlash.names(draft, feed: self)
        else { return nil }
        return ChatAsk.words(draft)
    }

    /// Where a file picked for the field goes, once it was read.
    func target() -> FileTarget {
        let id = reads, writing = writing, asked = fileAsked
        return FileTarget { [weak self] more in
            guard self?.reads == id else { return }
            self?.reading += more
            if more < 0 { self?.heldGoes() }
        } add: { [weak self] file in
            // What followed the conversation may have ended meanwhile, and
            // the chat with it: the words it was picked for are there still.
            guard let self else { return writing.attached.append(file) }
            guard reads == id else { return }
            add(file, for: asked)
            writing.missing = []
        } failed: { [weak self] why in
            if self?.reads == id { self?.problemWithSend = why }
        } unread: { [weak self] file in
            if self?.reads == id { self?.unread.append(file) }
        }
    }

    /// One that was not read is tried once more.
    func readAgain(_ file: UnreadFile) {
        unread.removeAll { $0.id == file.id }
        problemWithSend = nil
        target().take([file.read])
    }

    /// The words go without the files still being read: those come nowhere.
    func stopReading() {
        reads = UUID()
        reading = 0
        unread = []
        heldSend = nil
    }

    /// Answers a card that asks to allow something. Words given with its no
    /// leave the field; what was typed on since is the next message. The
    /// notes on a plan go with any answer to it, and with a yes to a folder the
    /// files that are to be brought to it.
    func answer(_ card: ChatItem, _ choice: String, words: String? = nil, copy: [String] = []) async {
        let writing = writing
        let plan = card["plan"]?.string
        guard !answering.contains(card.id) else { return }
        Tick.light()
        hasRead()
        guard let told = PlanNote.message(plan.map { writing.plans.waiting(on: $0) } ?? [], with: words ?? "") else {
            refused[card.id] = Self.tooMuch
            return
        }
        answering.insert(card.id)
        defer {
            answering.remove(card.id)
            followPlans()
        }
        refused[card.id] = nil
        var line: [String: Any] = ["do": "answer", "ask": card.id, "choice": choice]
        if !told.isEmpty { line["words"] = told }
        if !copy.isEmpty {
            line["copy"] = copy
            bringing.begins(copy, of: card.trust)
        }
        line["in"] = session.folder
        do {
            try await session.request(line)
            if plan != nil { writing.plans.went(with: told, for: card.id) }
            // The emptied field is told at once, or the computer's copy of
            // the draft brings the words back.
            let field = String(draft.drop(while: \.isWhitespace))
            if let words, field.hasPrefix(words) {
                draft = String(field.dropFirst(words.count).drop(while: \.isWhitespace))
                typed()
            }
            tookIt()
        } catch ChatFailure.refused(let why) {
            sentOff = nil
            if !copy.isEmpty { bringing.ends() }
            refuse(card.id, why)
        } catch {}
    }

    /// Shows a picture large.
    func look(at picture: ChatPicture) { looking = picture }
    /// The diagram that is looked at large.
    @ObservationIgnored let drawings = ChatDrawingLook()

    /// One of its items as it is now, also while it grows.
    func item(_ id: String) -> ChatItem? {
        _ = grown
        return items.last { $0.id == id }
    }

    /// More words came to these items: whoever shows one shows it anew, and nothing else is looked at.
    private func grew(_ ids: Set<String>) {
        let told = session.items
        let isAlone = told.count == held.count && ids.allSatisfy { id in
            guard let at = told.lastIndex(where: { $0.id == id }), held[at].id == id else { return false }
            // The first words of one make a row of it, and by those of a plan the notes on it are kept.
            return held[at].kind == "step" || !held[at].blank && held[at]["plan"]?.bool != true
        }
        guard isAlone else { return sync() }
        held = told
        stand.heard(told)
        grown += 1
        keeping.told(self)
    }

    private func sync() {
        if keeping.holds(self) {
            if ready { ready = false }
            return keeping.told(self)
        }
        // The ids of another conversation may be those of this one, and its
        // agent and its folder others.
        if let hello, session.hello?.chat != hello.chat {
            shelf.clear()
            looked = PlansLooked()
            taken = ChatTaken()
            goingBack = nil
            comingBack = []
            leftOff.forget()
            fetched.end()
            plays.end()
            closeInner()
            (commands, commandsRead) = ([], false)
            (paths, pathsReader, pathsFailed) = (nil, nil, false)
        }
        if openSteps { opened.formUnion(session.items.filter { $0.kind == "step" }.map(\.id)) }
        if session.hello?.epoch == hello?.epoch {
            let told = session.left.keys.filter { left[$0] == nil && opens($0) }
            if !told.isEmpty { openBefore.formUnion(items.map(\.id).filter(Set(told).contains)) }
        }
        items = session.items
        let named = Self.named(items)
        if named != self.named { self.named = named }
        if going != nil || session.state?["going"]?.string != nil { changed = .now }
        if let queue = state?.queue, !queue.isEmpty, queue != session.state?.queue { queueMoved = .now }
        state = keeping.isCopy && !session.ready ? session.state?.atRest : session.state
        if form != state?.form {
            form = state?.form
            onForm?()
        }
        let phase = state?.phase ?? ""
        if phase != self.phase { self.phase = phase }
        // One that went, or that is changed in the field, is closed when it is there again.
        if !openWaiting.isEmpty { openWaiting.formIntersection(queued.map(\.id) + outbox.map(\.key)) }
        stand.heard(items, renewed: session.hello?.epoch != hello?.epoch)
        if session.hello?.epoch != hello?.epoch {
            linked.forget()
            drawings.folds = [:]
            visuals.askAnew()
            began = nil
            openBefore = []
            if !rests.isEmpty { rests = [:] }
        }
        hello = session.hello
        let met = session.ready && !ready
        time(begins: ready && session.ready)
        ready = session.ready
        more = session.more
        floor = session.floor
        began = began ?? floor
        if ready { denied = 0 }
        if met { fetched.back() }
        if within != nil { return standsInside() }
        if let told = session.draft { draftArrived(told) }
        if ready { followQuestion() }
        followPlans()
        if fieldNote == ChatWriting.queued, asked == nil { fieldNote = nil }
        if met {
            if problemWithSend == Self.notYet { problemWithSend = nil }
            draftsMet()
            wentBack()
            takeOut()
        }
        bringWanted()
        newer()
        for (turn, at) in sights where ready && !lacks(turn) {
            sights[turn] = nil
            open(turn, at: at)
            // With the messages alone it had no line to go to before.
            if shows.saidOnly { sought = .init(id: turn) }
        }
        stands()
        complete()
        keeping.told(self)
        pagesGo()
    }

    /// What its pages go by, and those of what was opened of it.
    private func pagesGo() {
        let terms = visualTerms
        visuals.goes(by: terms)
        for one in inner { one.feed.visuals.goes(by: terms) }
    }

    private var visualTerms: VisualPages.Terms {
        let access = ChatAccess(state)
        // While it plans its agent asks, whatever it goes back to.
        return .init(
            full: access?.current == "full" && access?.plan?.on != true, older: ready && hello?.visuals != true,
            away: !ready && !reaches)
    }

    /// Nothing is written, asked or kept of what lies in a step but over the conversation it is in.
    private func standsInside() {
        if session.trouble != problem { problem = session.trouble }
        let work = session.work
        if work != self.work { self.work = work }
        let since = work.flatMap { $0.state == "doing" ? $0["began"]?.number : nil }
        if since != workingSince { workingSince = since }
        complete()
    }

    /// What is shown apart from the conversation, each told on only where it is another.
    private func stands() {
        let agents = session.agents?.all
        if agents != self.agents { self.agents = agents }
        let since = items.last { $0.kind == "turn" && $0["end"] == nil }?["began"]?.number
        if since != workingSince { workingSince = since }
        let todos = ChatTodoList(items, state)
        if todos != self.todos { self.todos = todos }
        let running = running
        atWork = Set(running.map(\.id))
        let byItself = ChatByItself(running, of: self)
        if byItself != self.byItself { self.byItself = byItself }
    }

    // MARK: Where the person left off

    /// Why a chat is not in sight: no list of it is there, something lies over it, or the
    /// app is away.
    struct Hidden: OptionSet {
        let rawValue: Int
        static let list = Self(rawValue: 1), page = Self(rawValue: 2), app = Self(rawValue: 4)
    }
    @ObservationIgnored private var hidden: Hidden = .list
    @ObservationIgnored private var leftOff = ChatLeftOff()
    /// The files its answers name in plain words.
    @ObservationIgnored private(set) lazy var linked = ChatLinked(session)
    /// The pages its answers show.
    @ObservationIgnored private(set) lazy var visuals: VisualPages = VisualPages(session, of: outer?.visuals)
    @ObservationIgnored let read = ChatRead()
    /// The words after which the line "New" stands.
    private(set) var newAfter: ChatLeftOff.Place?

    func hide(_ by: Hidden, _ hides: Bool) {
        if hides {
            hidden.insert(by)
            leftOff.leaves(items, sleeps: by == .app)
            keeping.leaves(self, sleeps: by == .app)
            visuals.keepHeights()
        } else {
            hidden.remove(by)
            if hidden.isEmpty { leftOff.comes() }
        }
        linked.inFront = hidden.isEmpty
        visuals.inFront = hidden.isEmpty
        newer()
    }

    /// The person wrote or answered here.
    func hasRead() {
        leftOff.reads()
        newer()
    }

    private func newer() {
        guard within == nil else { return }
        leftOff.told(items, ready: ready)
        if leftOff.after != newAfter { newAfter = leftOff.after }
    }

    // MARK: Since when something goes on

    /// The time at `date` by the clock of the chat's computer, which what it tells is
    /// counted by (0.48). It stands while nothing is told: how long something goes on is
    /// known only up to then.
    func clock(_ date: Date = .now) -> Date {
        if let outer { return outer.clock(date) }
        return (keeping.asOf.map { min(date, $0) } ?? date).addingTimeInterval((hello?.ahead ?? 0) / 1000)
    }

    /// Since when a step goes on, by that clock; none where nobody knows.
    func since(_ step: ChatItem) -> Double? {
        let now = state?.now
        return step["began"]?.number ?? (now?.item == step.id ? now?.since : nil) ?? seen[step.id]
    }

    /// `begins`: a step that is new here begins now; one that ran as the conversation
    /// came began at some time before.
    private func time(begins: Bool) {
        var going = [String: Double]()
        for item in items where item.kind == "step" && item.state == "doing" {
            going[item.id] = seen[item.id] ?? (begins ? clock().timeIntervalSince1970 * 1000 : nil)
        }
        if let now = state?.now, let item = now.item, let since = now.since { going[item] = since }
        seen = going
    }

    // MARK: The rest of a turn that was told folded

    private func lacks(_ turn: String) -> Bool { items.first { $0.id == turn }.map(session.lacks) ?? false }

    /// Whether a turn is to stand open: once a press opened it, or what followed a message in it, until
    /// another folds that.
    private func opens(_ turn: String) -> Bool {
        opened.contains(turn)
            || opened.contains { id in
                id.hasPrefix(ChatTogether.part) && items.contains { $0.turn == turn && $0.id == id.dropFirst(ChatTogether.part.count) }
            }
    }

    /// Asks for the rest of the turns that are to stand open, one after the other from
    /// the newest on. Until all of it is here one stands as it did, and after a moment
    /// says that it is coming.
    private func complete() {
        for turn in rests.keys where !opens(turn) { rests[turn] = nil }
        for turn in sights.keys where !opens(turn) { sights[turn] = nil }
        cut = cut.filter { opens($0) && lacks($0) }
        openBefore = openBefore.filter { opens($0) && session.left[$0] != nil }
        let left = session.left.filter { !openBefore.contains($0.key) }.merging(cut.map { ($0, 0) }) { told, _ in told }
        if left != self.left {
            // What one was opened for comes only now: as if it was pressed again.
            if self.left.keys.contains(where: { left[$0] == nil && opens($0) }) { stand.presses() }
            self.left = left
        }
        if let asks {
            for turn in asks.turns where asks.slow && opens(turn) && rests[turn] == nil && lacks(turn) { rests[turn] = .coming }
            return
        }
        guard ready,
            let turn = items.last(where: {
                $0.kind == "turn" && rests[$0.id] != .failed && opens($0.id) && session.lacks($0)
            })?.id
        else { return }
        let turns = ChatTogether.all(with: turn, in: items)
        asks = (turns, false)
        let slow = Task { [weak self] in
            try? await Task.sleep(for: Self.slow)
            guard !Task.isCancelled, let self else { return }
            asks?.slow = true
            complete()
        }
        Task { [weak self, session] in
            let came: Bool
            do {
                try await session.whole(turn: turn, with: turns)
                came = true
            } catch { came = false }
            slow.cancel()
            guard let self else { return }
            asks = nil
            for turn in turns { if came { if rests[turn] != nil { rests[turn] = nil } } else if lacks(turn) { rests[turn] = .failed } }
            complete()
        }
    }
    private static let slow: Duration = .milliseconds(300)

    /// A press on a finished turn's line: it opens once all of it is here, or folds, and with it those that are
    /// one with it.
    func press(_ turn: String) {
        stand.presses()
        let turns = ChatTogether.all(with: turn, in: items)
        if !opened.isDisjoint(with: turns) { return opened.subtract(turns) }
        // The last one stands open by itself where it was stopped: a press shuts it.
        if let stopped = Self.stopped(items), turns.contains(stopped), session.left[stopped] == nil,
            opened.insert(Self.shut + stopped).inserted
        {
            return
        }
        for turn in turns where session.left[turn] == nil && lacks(turn) { cut.insert(turn) }
        opened.formUnion(turns)
    }

    /// The last turn, where it was stopped and nothing was said since: what it had done stays to be read until the next
    /// one begins.
    static func stopped(_ items: [ChatItem]) -> String? {
        guard let last = items.last(where: { $0.kind == "turn" }), last["end"]?.string == "stopped",
            !items.contains(where: { $0.kind == "user" && $0.at > last.at && $0.state != "waiting" && $0.turn == nil })
        else { return nil }
        return last.id
    }
    /// Before the id of such a one: a person shut it.
    static let shut = "shut-"

    /// The rest of a turn is asked for again.
    func again(_ turn: String) {
        for turn in ChatTogether.all(with: turn, in: items) { rests[turn] = nil }
        complete()
    }

    private func lost(_ error: Error) {
        sync()
        let none = error as? ChatFailure == ChatFailure.none
        // A chat of its own comes back, as after an update. One that was
        // followed is over.
        if let named = followed(), !named || none && denied >= Self.late {
            problem = ChatFailure.none.localizedDescription
            gone = true
            questionsEnd()
            return
        }
        denied = none ? denied + 1 : 0
        problem = nil
        // The stream ended under a live Bridge.
        again()
    }

    // MARK: Rows

    /// What the feed draws, in order.
    enum Row: Identifiable, Equatable {
        case user(ChatItem)
        /// A turn's head: "Worked for 1 m 12 s · 5 steps ›", open or folded,
        /// with the pictures folded away. `folds`: something of it is out of
        /// sight while it is folded; else there is nothing to press. Of one that runs,
        /// that something will fold: until then its head says nothing, then for how long
        /// it has worked. `failed`: how many of its steps, as far as they were not mended since.
        case turn(ChatItem, open: Bool, pictures: [ChatPicture], steps: Int, folds: Bool, failed: Int = 0)
        /// Under the head of one that was opened and is not all here: that the rest is
        /// coming, or did not.
        case rest(ChatItem, steps: Int, failed: Bool)
        /// Under a message that was sent into the work of a turn that is over: "Continued for 2 m · 14 steps",
        /// which folds by itself what followed it.
        case went(ChatItem, from: String, ChatTogether.Went, open: Bool)
        /// `apart`: work was done between it and the words above it that is
        /// out of sight.
        case text(ChatItem, apart: Bool = false)
        case thought(ChatItem)
        /// Steps in a row: those folded into one line, "› Read 3 files, ran 2
        /// commands", then the ones shown; `open`, the line stays over all of
        /// them, to fold them again. What is inside one, a sub-agent's work,
        /// comes after it and names it as `in`.
        case steps(id: String, folded: [ChatItem], shown: [ChatItem], open: Bool = false)
        /// Three sub-agents or more begun one after the other: one line, "3 sub-agents 1 done, 2
        /// working", and while one of them works those `shown` under it, of many those that say most. Its
        /// person shuts them, or opens them once all are over; one that asks them stays in sight.
        case agents(id: String, [ChatItem], shown: [ChatItem], open: Bool)
        case note(ChatItem)
        case ask(ChatItem)
        /// Under a finished turn: "4 files +42 −7", what ran in it, and the
        /// buttons that copy its last words and go on from them. `newest`:
        /// the last of these. `file`: the name of the only one it changed, where that is known.
        case foot(ChatItem, words: ChatItem?, newest: Bool = false, file: String? = nil)
        /// Where the conversation was compacted: a quiet break.
        case compacted(ChatItem)
        /// How many steps of a turn are of a kind that no chat shows: the last of them, and whether they are there all the
        /// same, for this turn.
        case hidden(ChatItem, count: Int, open: Bool)
        /// The place of what is on its way: between what is held from long before and
        /// the part held without a gap up to the end.
        case between
        /// Where the person left off, over the row at this place.
        case new(at: Double)
        /// The list of what the agent did, at its place in a turn that is over: while it runs
        /// that stands over the field.
        case plan(ChatItem)
        /// The end, while something goes on: what the agent does now, and since when.
        case now(ChatGoing)
        /// The end, once the conversation has a project: where it goes on, and the way back
        /// as long as there is one.
        case moved(ChatMoved)

        /// The same with what grows in it as it is `now`; nil where none of that is another.
        func grown(_ now: (String) -> ChatItem?) -> Row? {
            func grows(_ item: ChatItem) -> ChatItem? {
                guard item.open || item.state == "doing", let now = now(item.id), now != item else { return nil }
                return now
            }
            switch self {
            case .text(let item, let apart): return grows(item).map { .text($0, apart: apart) }
            case .thought(let item): return grows(item).map { .thought($0) }
            case .steps(let id, let folded, var shown, let open):
                var isOther = false
                for at in shown.indices { if let now = grows(shown[at]) { (shown[at], isOther) = (now, true) } }
                return isOther ? .steps(id: id, folded: folded, shown: shown, open: open) : nil
            case .agents(let id, let group, var shown, let open):
                var isOther = false
                for at in shown.indices { if let now = grows(shown[at]) { (shown[at], isOther) = (now, true) } }
                return isOther ? .agents(id: id, group, shown: shown, open: open) : nil
            default: return nil
            }
        }

        /// The turn it is of.
        var turn: String? {
            switch self {
            case .turn(let item, _, _, _, _, _), .foot(let item, _, _, _), .rest(let item, _, _), .went(let item, _, _, _):
                item.id
            case .steps(_, let folded, let shown, _): (shown.first ?? folded.first)?.turn
            case .agents(_, let group, _, _): group.first?.turn
            case .user(let item), .text(let item, _), .thought(let item), .note(let item), .ask(let item),
                .compacted(let item), .plan(let item), .hidden(let item, _, _):
                item.turn
            case .between, .new, .now, .moved: nil
            }
        }

        /// Whether a step has a line of its own in it, or the one of all edits of its file.
        func shows(_ step: String) -> Bool {
            switch self {
            case .steps(_, _, let shown, _), .agents(_, _, let shown, _):
                shown.contains { $0.id == step || $0.edits.contains(step) }
            default: false
            }
        }

        /// Whether an item stands in it, as its own row or on a line of it.
        func has(_ item: String) -> Bool { id == item || shows(item) }

        /// Whether a step is in it, shown or folded.
        func holds(_ step: String) -> Bool {
            switch self {
            case .steps(_, let away, _, _), .agents(_, let away, _, _):
                shows(step) || away.contains { $0.id == step || $0.edits.contains(step) }
            default: false
            }
        }

        /// The place of the first of what it shows.
        var at: Double {
            switch self {
            case .user(let item), .text(let item, _), .thought(let item), .note(let item), .ask(let item),
                .compacted(let item), .plan(let item), .turn(let item, _, _, _, _, _), .foot(let item, _, _, _),
                .rest(let item, _, _), .went(let item, _, _, _), .hidden(let item, _, _):
                item.at
            case .steps(_, let folded, let shown, _): min(folded.first?.at ?? .infinity, shown.first?.at ?? .infinity)
            case .agents(_, let group, _, _): group.first?.at ?? .infinity
            case .between: -.infinity
            case .new(let at): at
            case .now, .moved: .infinity
            }
        }

        /// The steps it draws that go on by themselves.
        var atWork: [String] {
            let steps: [ChatItem] =
                switch self {
                case .steps(_, _, let shown, _): shown
                case .agents(_, let group, _, _): group
                default: []
                }
            return steps.filter { $0.byItself && $0.state == "doing" }.map(\.id)
        }

        /// What stands where steps are missing.
        static let gap = "between"
        /// Before the id of a turn, among what is open: the steps of the kinds that no chat shows stand in it.
        static let hidden = "hidden-"
        /// Before the id of its first step, a run of steps' own, and that of sub-agents in one line.
        static let run = "steps-"
        static let group = "agents-"
        /// Among what is open: that those of such a line are shut while one of them works, or stand there, all
        /// of them, however many.
        static func agents(_ id: String, works: Bool) -> String { group + id + (works ? "-shut" : "") }
        var id: String {
            switch self {
            case .user(let item), .text(let item, _), .thought(let item), .note(let item), .ask(let item):
                item.id
            case .turn(let item, _, _, _, _, _): "turn-" + item.id
            case .rest(let item, _, _): "rest-" + item.id
            case .went(_, let from, _, _): ChatTogether.part + from
            case .steps(let id, _, _, _): Self.run + id
            case .agents(let id, _, _, _): Self.group + id
            case .foot(let item, _, _, _): "foot-" + item.id
            case .compacted(let item), .plan(let item): item.id
            case .hidden(let item, _, _): Self.hidden + (item.turn ?? item.id)
            case .between: Self.gap
            case .new: "new"
            case .now: "now"
            case .moved: "moved"
            }
        }
    }

    /// The feed in rows: a finished turn folds to its head, its last words
    /// and what it left running in the background; a running one shows what
    /// comes, with what ended folded as the person chose. Messages
    /// waiting in the queue stand above the composer, not here.
    var rows: [Row] {
        let floor = more ? self.floor : nil
        return Self.rows(
            Self.whole(items, more: more, floor: floor), state: state, opened: opened, shows: shows, hides: hides, over: over,
            left: left, rests: rests, floor: floor)
    }
    /// How much of the work shows: the phone's one choice for every chat.
    var shows = ChatShows.current
    /// And which kinds of rows never do.
    var hides = ChatHides.current

    /// What a feed shows of what it holds: while older items may come before the
    /// part held without a gap, which begins at `floor`, a turn a page cut in two
    /// waits for its head. Shown, its rows would fold as the head came, under
    /// what is being read. All of it when nothing else is held: a turn longer
    /// than the pages held. Of what is held from before that part only what its
    /// rows lie in, and what waits for somebody: a step at work from there is
    /// counted, and has its row once a page brought what is around it.
    static func whole(_ items: [ChatItem], more: Bool, floor: Double? = nil) -> [ChatItem] {
        guard more else { return items }
        let at = floor.map { floor in items.firstIndex { $0.at >= floor } ?? items.endIndex } ?? 0
        let (before, part) = (items[..<at], items[at...])
        let here = Set(before.lazy.map(\.id))
        /// Whether it is the tail of what is not here.
        func cut(_ item: ChatItem) -> Bool {
            (item.turn ?? item["in"]?.string).map { !here.contains($0) } ?? false
        }
        let head = part.firstIndex { $0.kind == "turn" } ?? part.startIndex
        let start = part[..<head].lastIndex(where: cut).map { $0 + 1 } ?? part.startIndex
        let shown = part[start...]
        guard !before.isEmpty else { return Array(shown) }
        var holds = Set<String>()
        func lies(_ item: ChatItem) { holds.formUnion([item.turn, item["in"]?.string].compactMap(\.self)) }
        func stays(_ item: ChatItem) -> Bool { holds.contains(item.id) || item.unsettled && item.kind != "step" }
        shown.forEach(lies)
        for item in before.reversed() where stays(item) { lies(item) }
        return before.filter(stays) + shown
    }

    /// A press on the pictures folded away with a finished turn.
    func openPictures(of turn: String) {
        stand.presses()
        for turn in ChatTogether.all(with: turn, in: items) { open(turn) { !ChatPicture.of($0).isEmpty } }
    }

    /// What ran in a turn, as it is told now.
    func ran(in turn: String) -> ChatRan? { items.first { $0.id == turn }.flatMap { ChatRan($0) } }

    /// A press on that. Where there is no row to say of it, it is in the turn
    /// itself. Of turns that are one another may tell it (`ranIn`).
    func openRan(of turn: ChatItem) {
        let id = turn["ranIn"]?.string ?? turn.id
        guard let ran = ChatRan(turn), !ran.rows(items, me: session.by, device: "").isEmpty else {
            return openCommands(of: id)
        }
        ranPath = []
        sheet = .ran(id)
    }

    /// The turn with every command of it in sight, from its head on: those
    /// What Ran has no row for are there.
    func openCommands(of turn: String) {
        open(turn) { $0["verb"]?.string == "run" }
        sought = .init(id: turn)
        if case .ran = sheet { sheet = nil }
    }

    func open(_ turn: String, at wanted: @escaping (ChatItem) -> Bool) {
        // What is not here yet cannot be opened: the turn first, and that in it then.
        if lacks(turn) {
            sights[turn] = wanted
            if opens(turn) { return again(turn) }
            return press(turn)
        }
        opened = Self.open(turn, at: wanted, items, state: state, opened: opened, shows: shows, hides: hides, over: over)
    }

    /// What is open after that: the turn, each line of its steps that folds one of
    /// those, and the steps one stands inside of, so that a single press shows them all.
    static func open(
        _ turn: String, at wanted: (ChatItem) -> Bool, _ all: [ChatItem], state: ChatState?, opened: Set<String>,
        shows: ChatShows = .hide, hides: ChatHides = .init(), over: Bool = false
    ) -> Set<String> {
        var opened = opened
        opened.insert(turn)
        // Of the messages alone an open turn has no steps, unless they are asked for.
        if shows.saidOnly { opened.insert("steps-" + turn) }
        var within = [String: String]()
        for item in all { within[item.id] = item["in"]?.string }
        var seen = all.filter { $0.turn == turn && $0.kind == "step" && wanted($0) }
        for step in seen {
            var at = step.id
            while let over = within[at], opened.insert(over).inserted { at = over }
            // The step of the turn itself that it is in.
            while let over = within[at] { at = over }
            if at != step.id, let own = all.first(where: { $0.id == at }) { seen.append(own) }
        }
        let steps = Set(seen.map(\.id))
        // One of a kind that no chat shows stands there with the others of its turn.
        if seen.contains(where: { hideable($0).map(hides.has) == true }) { opened.insert(Row.hidden + turn) }
        // What followed a message in it folds by itself.
        let after = ChatTogether(all.filter { $0["in"] == nil }).after
        for item in seen where within[item.id] == nil {
            if let message = after[item.id] { opened.insert(ChatTogether.part + message) }
        }
        for row in rows(all, state: state, opened: opened, shows: shows, hides: hides, over: over) {
            switch row {
            case .steps(let id, let folded, _, _) where folded.contains { steps.contains($0.id) || !steps.isDisjoint(with: $0.edits) }:
                opened.insert("fold-" + id)
            case .agents(let id, let group, _, _) where group.contains { steps.contains($0.id) }:
                // Those of one at work stand open unless they were shut, and all of many once that is asked for.
                opened.remove(Row.agents(id, works: true))
                opened.insert(Row.agents(id, works: false))
            default: break
            }
        }
        return opened
    }

    /// `left` and `rests`: the turns told folded, and what is said of those that were
    /// opened. `floor`: where the part held without a gap begins, while something lies
    /// before it. `live`: where the cell of the turn at work begins, when that is not
    /// at its head. No run of steps goes over either place.
    static func rows(
        _ all: [ChatItem], state: ChatState?, opened: Set<String>, shows: ChatShows = .hide, hides: ChatHides = .init(),
        over: Bool = false, left: [String: Int] = [:], rests: [String: Rest] = [:], floor: Double? = nil, live: Double? = nil
    ) -> [Row] {
        var rows = [Row]()
        func held(_ item: ChatItem) -> Bool { floor.map { item.at >= $0 } ?? true }
        // What is inside a step, by that step, apart from the rest.
        var inside = [String: [ChatItem]]()
        var items = [ChatItem]()
        items.reserveCapacity(all.count)
        // What a part of Moonship gave says that itself: no note over it does.
        let given = Set(all.lazy.filter { $0.part != nil }.map { $0.id + "-task" })
        // Nor does the note of a limit while the card over the field says it, with what can be done.
        let stopped = planStands(state) ? all.last { ChatFailed($0)?.limit != nil }?.id : nil
        for item in all where (given.isEmpty || !given.contains(item.id)) && item.id != stopped {
            if let step = item["in"]?.string { inside[step, default: []].append(item) } else { items.append(item) }
        }
        // What is thought now is the line that says what the agent does. Until it has words that
        // stands alone, and while the agent is at something else nothing says that it thinks,
        // but where the person opened it.
        if let now = state?.now, let at = items.lastIndex(where: { $0.kind == "thought" && $0.open }),
            items[at].blank || items[at].id != now.item && !opened.contains(items[at].id)
        {
            items.remove(at: at)
        }
        items = inTheirTurns(items)
        let turns = Dictionary(items.filter { $0.kind == "turn" }.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        // Turns that are one to the person fold as one, by the first of them: what is told of a turn
        // here is told of all of those.
        let joined = ChatTogether(items)
        let units = turns.mapValues(joined.unit)
        /// By what an item of a turn that is over folds: with all of it, or with what followed the
        /// message it came after.
        func part(_ item: ChatItem, _ unit: String) -> String {
            joined.after[item.id].map { ChatTogether.part + $0 } ?? unit
        }
        var pictures = [String: [ChatPicture]]()
        for item in all where item.kind == "step" && item["pictures"] != nil {
            guard let turn = item.turn else { continue }
            pictures[units[turn] ?? turn, default: []] += ChatPicture.of(item)
        }
        var steps = [String: [ChatItem]]()
        for item in items where item.kind == "step" { if let turn = item.turn { steps[turn, default: []].append(item) } }
        /// The name of the one file that the edits of a turn went into.
        func edited(_ turn: String) -> String? {
            let files = Set((steps[turn] ?? []).lazy.filter { $0["verb"]?.string == "edit" && $0.state == "done" }.flatMap(\.names))
            return files.count == 1 ? files.first.map(ChatTurnChange.named) : nil
        }
        /// With the messages alone a step has a line only where a person asked for it: for all of
        /// its turn, or for it while it went on by itself.
        func asked(_ step: ChatItem) -> Bool {
            opened.contains(step.id) || opened.contains("steps-" + (step.turn ?? ""))
        }
        /// What waits stands over the field, until the conversation ends.
        func waits(_ item: ChatItem) -> Bool { item.kind == "user" && item.state == "waiting" && !over }
        // The words of a turn that stay once it folds, as its program tells them (0.51).
        let tells = Set(turns.values.lazy.filter { $0["keeps"] != nil }.map(\.id))
        let kept = tells.isEmpty ? [] : Set(turns.values.flatMap { $0["keeps"]?.strings ?? [] })
        // Of each turn the last words that stay of it, and those of all that are one with it; the last of
        // all they hold, whether something of them goes on, and whether they did anything but answer, or be
        // compacted.
        var lastWords = [String: String]()
        var ends = [String: (id: String, at: Double)]()
        var last = [String: String]()
        var running = Set<String>()
        var worked = Set(left.keys.map { units[$0] ?? $0 })
        // Those at work that hold what will fold once they are over.
        var builds = Set<String>()
        // How often they worked with no word between, and those of which some is still on its way: how often
        // these did nobody knows yet.
        var stretches = [String: Int]()
        let torn = Set(turns.values.lazy.filter { !held($0) || left[$0.id] != nil }.map { units[$0.id] ?? $0.id })
        var works: String?
        // Sub-agents begun one after the other, by the first of them, and those of whom one works.
        var beside = [String: String]()
        var (lead, busy): ((unit: String, id: String)?, Set<String>) = (nil, [])
        for item in items where !waits(item) {
            guard let turn = item.turn, let unit = units[turn] ?? item.turn else {
                (works, lead) = (nil, nil)
                continue
            }
            last[unit] = item.id
            if item.kind == "text", !tells.contains(turn) || kept.contains(item.id) {
                lastWords[turn] = item.id
                ends[unit] = (item.id, item.at)
            }
            if item.helper {
                let first = lead.flatMap { $0.unit == unit ? $0.id : nil } ?? item.id
                (lead, beside[item.id]) = ((unit, first), first)
                if item.state == "doing" { busy.insert(first) }
            } else if item.kind != "thought" && item.kind != "note" {
                lead = nil
            }
            if item.kind == "thought" || isWork(item) {
                if works != unit { stretches[unit, default: 0] += 1 }
                works = unit
            } else {
                works = nil
            }
            if item.kind == "step" && item.state == "doing" && (!shows.saidOnly || asked(item)) { running.insert(unit) }
            if item.kind != "text" && item.kind != "user" && !quick(item) && !ChatAsk.decided(item) && !compacts(item) {
                worked.insert(unit)
                if !item.open, !shows.saidOnly, turns[turn]?["began"]?.number ?? 0 > 0 { builds.insert(turn) }
            }
        }
        // The answer to each thing said into a turn, where its program does not tell which that is.
        let answers = answers(items)
        /// Whether a folded turn keeps it in sight: only what the person decided, the answer to what
        /// they said into it, the turn's last words, its failure and its files, and that it could not
        /// be recorded: what to know before taking it back. As the window: what was cut, cut off or
        /// begun again, a warning after its last words, a note with its action, and where what worked
        /// is hidden, a step that went wrong. A compaction goes with what else it did, and stays
        /// where that is nothing.
        func stays(_ item: ChatItem, in turn: ChatItem) -> Bool {
            let unit = units[turn.id] ?? turn.id
            return switch item.kind {
            case "text":
                (tells.contains(turn.id) ? kept.contains(item.id) : lastWords[turn.id] == item.id || shows != .answers && answers.contains(item.id))
                    || shows == .answers && opened.contains(item.id)
            case "note" where compacts(item): !worked.contains(unit)
            case "note":
                turn["end"]?.string == "failed" || Self.unrecorded(item) || item["action"] != nil
                    || ["cut", "cut-off", "again"].contains(item["of"]?.string ?? "")
                    || ["warn", "bad"].contains(item["tone"]?.string ?? "") && item.at > ends[unit]?.at ?? -.infinity
            case "step": shows == .hide && item.state != "doing" && Self.wentWrong(item)
            default: ChatAsk.decided(item)
            }
        }
        /// What has something to fold away, or to show again.
        var folds = Set(left.keys.map { units[$0] ?? $0 })
        for item in items where !waits(item) {
            guard let turn = item.turn.flatMap({ turns[$0] }), !stays(item, in: turn) else { continue }
            // What has no line in an open turn either is not missed in a folded one, nor a step that
            // goes on: it stands under the last words.
            let seen =
                switch item.kind {
                case "user": false
                case "plan": !shows.saidOnly && turn["end"] != nil && !item.planned.isEmpty
                case "text": !item.blank
                case "thought": shows == .everything || shows == .hide && (item.open || opened.contains(item.id))
                case "step": item.state != "doing" && (!shows.saidOnly || asked(item))
                case "note", "ask": true
                default: item["title"]?.string != nil
                }
            if seen { folds.insert(part(item, units[turn.id] ?? turn.id)) }
        }
        // What is over is one line until a press opens it, and all of it is here.
        var stood = Set<String>()
        for (first, turns) in joined.parts where turns.contains(where: { opened.contains($0.id) }) {
            if turns.allSatisfy({ left[$0.id] == nil }) { stood.insert(first) }
        }
        if let last = Self.stopped(items), left[last] == nil, !opened.contains(shut + last) { stood.insert(units[last] ?? last) }
        for item in joined.went.isEmpty ? [] : items where joined.went[item.id] != nil {
            guard opened.contains(ChatTogether.part + item.id), let unit = item.turn.flatMap({ units[$0] }) else { continue }
            if joined.turns(unit).allSatisfy({ left[$0.id] == nil }) { stood.insert(ChatTogether.part + item.id) }
        }
        // Of a kind that no chat shows, by the turn: they are in sight once that is asked for in it, or one was opened.
        var away = Set<String>()
        var hidden = [String: (last: ChatItem, count: Int)]()
        if !hides.kinds.isEmpty, !shows.saidOnly {
            for item in items {
                guard let turn = item.turn, !opened.contains(item.id), hideable(item).map(hides.has) == true else { continue }
                if !opened.contains(Row.hidden + turn) { away.insert(item.id) }
                if item.kind == "step" { hidden[turn] = (item, (hidden[turn]?.count ?? 0) + 1) }
            }
        }
        let ofTurn = hidden.isEmpty ? [:] : Dictionary(items.compactMap { item in item.turn.map { ($0, item.id) } }, uniquingKeysWith: { $1 })
        /// The steps that ask the person something now, and those they are inside of.
        let questioned = Set(
            all.lazy.filter { $0.kind == "ask" && $0.state == "open" }
                .flatMap { [$0["step"]?.string, $0["in"]?.string].compactMap(\.self) })
        func isAsked(_ step: ChatItem) -> Bool {
            questioned.contains(step.id) || (inside[step.id] ?? []).contains(where: isAsked)
        }
        /// A step and, under it, a sub-agent's work in it: all of it once
        /// opened, the last step while it goes on. One whose steps are not told says itself
        /// what it does; and each what it came back with.
        func lines(_ step: ChatItem) -> [ChatItem] {
            let work = inside[step.id] ?? []
            if opened.contains(step.id) { return [step] + work.flatMap(lines) }
            if step.state == "doing", let last = work.last(where: { $0.kind == "step" }) { return [step] + lines(last) }
            return [step] + [step.tells(asks: step.helper && isAsked(step))].compactMap(\.self)
        }
        /// Steps in a row, and thoughts between them and what of them was allowed, under the line that
        /// folds others of it: from three on, sub-agents begun one after the other are one line.
        func add(_ steps: [ChatItem], id: String? = nil, folded: [ChatItem] = [], open: Bool = false) {
            var (folded, first) = (folded, id)
            var run = [ChatItem]()
            func close() {
                guard !run.isEmpty || !folded.isEmpty else { return }
                let id = first ?? run.first?.id ?? folded[0].id
                rows.append(.steps(id: id, folded: folded, shown: run.flatMap(lines), open: open && !folded.isEmpty))
                (run, folded, first) = ([], [], nil)
            }
            var at = steps.startIndex
            while at < steps.endIndex {
                let group = Array(steps[at...].prefix { $0.helper })
                if group.count >= ChatWork.several {
                    close()
                    let works = ChatWork.works(group)
                    let open = opened.contains(Row.agents(group[0].id, works: works)) != works
                    let all = !works || opened.contains(Row.agents(group[0].id, works: false))
                    let seen = open ? (all ? group : ChatWork.first(group, asks: isAsked)) : group.filter(isAsked)
                    rows.append(.agents(id: group[0].id, group, shown: seen.flatMap(lines), open: open))
                    first = nil
                    at += group.count
                    continue
                }
                if steps[at].kind == "step" {
                    run.append(steps[at])
                } else {
                    close()
                    rows.append(steps[at].kind == "ask" ? .ask(steps[at]) : .thought(steps[at]))
                    first = nil
                }
                at += 1
            }
            close()
        }
        /// Of turns that are one, those whose files stand under them already.
        var named = Set<String>()
        /// What stays under the last words that stay of a finished turn. `all`: they are the last of all that
        /// are one with it; there stands what each of the others changed, once what ran in them, and what they
        /// left running.
        func foot(_ turn: ChatItem, words: ChatItem? = nil, all: Bool) {
            let unit = units[turn.id] ?? turn.id
            let group = joined.turns(unit)
            var (words, turn) = (words, turn.without(hides))
            if group.count > 1 {
                let ran = all ? joined.ran(unit) : nil
                turn.fields["ran"] = ran?["ran"]
                turn.fields["ranIn"] = ran.map { .string($0.id) }
                turn = turn.without(hides)
            }
            // What it changed, and what ran in it.
            let came = turn.changed.files > 0 || ChatRan.told(turn)
            if all, running.contains(unit) {
                let left = group.flatMap { steps[$0.id] ?? [] }.filter { step in
                    (step.state == "doing" || beside[step.id].map(busy.contains) == true)
                        && !stood.contains(part(step, unit)) && (!shows.saidOnly || asked(step))
                }
                add(left)
                // Alone under a step, the button would be that step's.
                if !left.isEmpty, !came { words = nil }
            }
            named.insert(turn.id)
            for var other in group where all && !hides.has(.files) && other["end"] != nil && other.changed.files > 0 {
                guard named.insert(other.id).inserted else { continue }
                other.fields["ran"] = nil
                rows.append(.foot(other, words: nil, file: other.changed.files == 1 ? other.changed.file ?? edited(other.id) : nil))
            }
            if came || words != nil {
                rows.append(
                    .foot(turn, words: words, file: turn.changed.files == 1 ? turn.changed.file ?? edited(turn.id) : nil))
            }
        }
        var run = [ChatItem]()
        // While it asks, a turn waits for the person, and says so.
        let asks = state?.phase == "asking" && !shows.saidOnly
        // A step whose approval is still open isn't drawn as running: the card is it.
        let asking = Set(items.filter { $0.kind == "ask" && $0.state == "open" }.compactMap { $0["step"]?.string })
        /// `newest`: nothing came after them yet. Each sub-agent has a line of its own among them, which
        /// says what came of it: what is before it and after it folds by itself.
        func flushSteps(newest: Bool = false) {
            defer { run = [] }
            guard !shows.saidOnly else { return add(run.filter { $0.kind != "step" || asked($0) }) }
            var rest = ChatWork.joined(run)[...]
            while let at = rest.firstIndex(where: \.helper) {
                fold(Array(rest[..<at]), newest: false)
                let group = rest[at...].prefix { $0.helper }
                add(Array(group))
                rest = rest[group.endIndex...]
            }
            fold(Array(rest), newest: newest)
        }
        /// Whether a line says something in the place of these: one alone stands itself.
        func many(_ items: [ChatItem]) -> Bool { items.count > 1 && items.contains { $0.kind != "ask" } }
        func fold(_ run: [ChatItem], newest: Bool) {
            guard let id = run.first?.id else { return }
            let turn = run[0].turn.flatMap { turns[$0] }
            let isOver = turn?["end"] != nil
            // Of a turn that was opened and did all it did at once, each has its line.
            if isOver, let unit = turn.flatMap({ units[$0.id] }), stretches[unit] == 1, !torn.contains(unit) { return add(run) }
            if shows == .everything {
                // What is over folds into one line, but for the last three of what a turn at work does
                // last. What goes on never does.
                let ended = run.filter { $0.state != "doing" && !$0.open }.dropLast(newest && turn != nil && !isOver ? 3 : 0)
                let open = opened.contains("fold-" + id)
                let over = turn == nil ? [] : ended.filter { open || !opened.contains($0.id) }
                let away = many(over) && !open ? Set(over.map(\.id)) : []
                return add(run.filter { !away.contains($0.id) }, id: id, folded: many(over) ? over : [], open: open)
            }
            // What went well folds into one line; what failed, what still runs and what was
            // stopped stay in sight.
            let done = run.filter { $0.well || $0.kind == "ask" }
            let well = done.filter { !opened.contains($0.id) }
            if many(done), opened.contains("fold-" + id) {
                add(run, id: id, folded: done, open: true)
            } else if many(well) {
                let away = Set(well.map(\.id))
                add(run.filter { !away.contains($0.id) }, id: id, folded: well)
            } else {
                add(run, id: id)
            }
        }
        /// How many of a turn's steps are not there, as one line where those that are there end.
        func sayHidden(_ turn: String) {
            guard let told = hidden.removeValue(forKey: turn) else { return }
            flushSteps()
            rows.append(.hidden(told.last, count: told.count, open: opened.contains(Row.hidden + turn)))
        }
        /// Whether something a finished turn folds away comes before the item.
        var leftOut = false
        /// Of turns that are one, folded: the words in sight last, and why the agent went on since.
        var (said, why): (ChatItem?, ChatItem?) = (nil, nil)
        /// Whether what follows is held without a gap, and is in the cell of the turn at
        /// work. That there was a gap is said once, where something over it is in sight:
        /// the head of a turn at work is not.
        var (whole, within) = (floor == nil, live == nil)
        for item in items where !waits(item) {
            if !whole, held(item) {
                whole = true
                flushSteps()
                let seen = rows.contains {
                    if case .turn(let turn, _, _, _, let folds, _) = $0 { turn["end"] != nil || folds } else { true }
                }
                if seen { rows.append(.between) }
            }
            if !within, let live, item.at >= live {
                within = true
                flushSteps()
            }
            let turn = (item.turn ?? joined.whys[item.id]).flatMap { turns[$0] }
            let unit = turn.flatMap { units[$0.id] } ?? ""
            let finished = turn?["end"]?.string != nil
            let folded = finished && !stood.contains(part(item, unit))
            // A thought that ended went well: it is hidden with what worked, and the steps before it
            // and after it are one run. One that the person opened is read, and stays.
            let wellThought =
                shows == .hide && item.kind == "thought" && !item.open && turn != nil && !folded
                && !opened.contains(item.id)
            let isLast = finished && !folded && turn.map { ofTurn[$0.id] == item.id } == true
            if !folded, away.contains(item.id) {
                if isLast, let turn { sayHidden(turn.id) }
                continue
            }
            // Of a turn at work the last words are not known yet: what asks and the line of what goes on are enough.
            if shows == .answers, item.kind == "text", turn != nil, !finished, item["plan"]?.bool != true, !opened.contains(item.id) {
                continue
            }
            // The list of a turn that runs stands over the field, and parts nothing here; nor does
            // a finished thought under five seconds there, which is no line of its own.
            if item.kind == "plan" && !finished { continue }
            if quick(item), turn != nil, !finished, !opened.contains(item.id) { continue }
            // With every step shown, what is thought between them folds with them; and so does, however
            // much of them shows, that the person allowed one.
            if !folded, turn != nil, item.kind == "thought" && shows == .everything || item.kind == "ask" && isWork(item) {
                if !shows.saidOnly {
                    run.append(item)
                    continue
                }
            }
            if item.kind != "step" && !wellThought { flushSteps() }
            if finished, !folded, item.kind == "text", let turn, lastWords[turn.id] == item.id { sayHidden(turn.id) }
            switch item.kind {
            case "user":
                rows.append(.user(item))
                (said, why) = (nil, nil)
                let from = ChatTogether.part + item.id
                if finished, !shows.saidOnly, let turn, let went = joined.went[item.id],
                    folds.contains(from) || left[turn.id] != nil && went.steps > 0
                {
                    rows.append(.went(turn, from: item.id, went, open: stood.contains(from)))
                    if let rest = rests[turn.id], opened.contains(from), !opened.contains(turn.id) {
                        rows.append(.rest(turn, steps: went.steps, failed: rest == .failed))
                    }
                }
            case "turn":
                // One that goes on with another goes by the line of that.
                guard units[item.id] == item.id else { break }
                (said, why) = (nil, nil)
                let open = item["end"] == nil || stood.contains(item.id)
                let group = joined.turns(item.id)
                let isOpened = opened.contains(item.id) || group.contains { opened.contains($0.id) }
                // While its beginning is on its way nobody knows how many steps it holds.
                let began = held(item)
                let head = joined.head(item, left: left) { began ? steps[$0] ?? [] : [] }
                let done = head.turn["end"]?.string == "done"
                let rest = group.lazy.compactMap { rests[$0.id] }.first
                // One that did nothing but answer has no head; with only
                // messages shown, one that went well has none either, but
                // where it was opened, to fold it again.
                let headed = !done || worked.contains(item.id) || isOpened || !began || joined.goesOn(item.id)
                let quiet = shows.saidOnly && !open && done && rest == nil
                if headed && !quiet {
                    // What the line of others says already, one that goes on with them does not.
                    let follows = joined.first[item.id] != item.id
                    rows.append(
                        .turn(
                            head.turn, open: open, pictures: open || shows.saidOnly ? [] : pictures[item.id] ?? [],
                            steps: head.steps,
                            folds: item["end"] == nil ? !follows && (asks || builds.contains(item.id)) : folds.contains(item.id),
                            failed: item["end"] == nil ? 0 : head.failed))
                }
                // Of one that stands open what is missing has a place of its own (`between`).
                if let rest, isOpened, rest == .failed || !open {
                    rows.append(.rest(item, steps: head.steps, failed: rest == .failed))
                }
                if item["end"]?.string != nil, ends[item.id] == nil, !open {
                    foot(group.last { $0["end"] != nil } ?? item, all: true)
                }
            case "note" where joined.whys[item.id] != nil:
                // Why it went on: in its place while it is at that and where all of it stands open, else only
                // between words of before and of after that both stay.
                if folded { why = item } else { rows.append(.note(item)) }
            case _ where folded:
                guard let turn, stays(item, in: turn) else {
                    leftOut = true
                    break
                }
                switch item.kind {
                case "text":
                    if let why, let said, said.turn != item.turn { rows.append(.note(why)) }
                    (said, why) = (item, nil)
                    // Said before the work left out here and after it, they are not one text.
                    var apart = false
                    if leftOut || left[turn.id] != nil, case .text = rows.last { apart = true }
                    rows.append(.text(item, apart: apart))
                case "note": rows.append(compacts(item) ? .compacted(item) : .note(item))
                case "step": rows.append(.steps(id: item.id, folded: [], shown: [item]))
                default: rows.append(.ask(item))
                }
                leftOut = false
            case "text": rows.append(.text(item))
            case "thought": if !shows.saidOnly, !wellThought { rows.append(.thought(item)) }
            case "step" where item["by"]?.string == "you" && item.turn == nil:
                // A line the person ran (`!`, Pi's and Codex's): a line of its own, the person's,
                // never folded with what the agent did.
                flushSteps()
                rows.append(.steps(id: item.id, folded: [], shown: lines(item)))
            case "step" where item.turn == nil && (item.id == "setup" || item.id.hasPrefix("setup-")):
                // The setup of each repository of the workspace stands as the
                // only one does: folded together they would not say which.
                flushSteps()
                run = [item]
                flushSteps()
            case "step":
                if !(item.state == "doing" && asking.contains(item.id)) { run.append(item) }
            case "plan": if !shows.saidOnly, !item.planned.isEmpty { rows.append(.plan(item)) }
            case "note":
                rows.append(compacts(item) ? .compacted(item) : .note(item))
            case "ask": rows.append(.ask(item))
            default:
                if item["title"]?.string != nil { rows.append(.note(item)) }
            }
            if isLast, let turn { sayHidden(turn.id) }
            if let turn, finished, item.id == lastWords[turn.id] {
                flushSteps()
                foot(turn, words: item, all: ends[unit]?.id == item.id)
            } else if let turn, finished, !folded, ends[unit] == nil, item.id == last[unit],
                joined.ran(unit) != nil || turn.changed.files > 0
                    || joined.turns(unit).contains(where: { $0["end"] != nil && $0.changed.files > 0 })
            {
                // One without last words says what ran in it at its end, and which files it changed.
                flushSteps()
                foot(turn, all: true)
            }
        }
        flushSteps(newest: true)
        if let last = items.last(where: { $0.kind == "turn" && $0["end"] == nil }) { sayHidden(last.id) }
        if let going = ChatGoing(state, of: all, after: rows) { rows.append(.now(going)) }
        if let moved = state?.moved, moved.undo { rows.append(.moved(moved)) }
        for at in rows.indices.reversed() {
            guard case .foot(let turn, let words, _, let file) = rows[at] else { continue }
            rows[at] = .foot(turn, words: words, newest: true, file: file)
            break
        }
        return rows
    }

    /// Whether it is of what an agent does between two things it says or asks: a step, but for a sub-agent, which
    /// has its own line, or that the person allowed one.
    private static func isWork(_ item: ChatItem) -> Bool {
        item.kind == "step" ? !item.helper : ChatAsk.allowed(item)
    }

    /// The messages whose sender a note over them says, "Pull requests sent
    /// this.": the note `<id>-task`, a scheduled task's and, since 0.29,
    /// every sender's. A computer of 0.28 puts none for any but a task's.
    static func named(_ items: [ChatItem]) -> Set<String> {
        Set(items.lazy.filter { $0.kind == "note" && $0.id.hasSuffix("-task") }.map { String($0.id.dropLast(5)) })
    }

    /// A step that failed, was stopped or refused, or a command that ended
    /// with another code than 0: in sight in a folded turn, as the window.
    static func wentWrong(_ item: ChatItem) -> Bool {
        item.bad || item.kind == "step" && ["stopped", "refused"].contains(item.state ?? "")
    }

    /// A note that its turn could not be recorded, or its new files kept:
    /// it stands in its turn, folded or not.
    static func unrecorded(_ item: ChatItem) -> Bool {
        item.kind == "note" && (item.id.hasPrefix("unrecorded-") || item.id.hasPrefix("unkept-"))
    }

    /// A note of a turn said once the next one began stands in its own
    /// turn, after the last of what it holds.
    static func inTheirTurns(_ items: [ChatItem]) -> [ChatItem] {
        guard items.contains(where: unrecorded) else { return items }
        var out = [ChatItem]()
        out.reserveCapacity(items.count)
        for item in items {
            guard unrecorded(item), let turn = item.turn,
                let last = out.lastIndex(where: { $0.turn == turn || $0.id == turn }), last + 1 < out.count
            else {
                out.append(item)
                continue
            }
            out.insert(item, at: last + 1)
        }
        return out
    }

    /// The agent's first words after each thing said into a running turn: what was asked there is
    /// answered there, and not in the turn's last words.
    static func answers(_ items: [ChatItem]) -> Set<String> {
        var (running, asked) = ("", false)
        var found = Set<String>()
        for item in items {
            switch item.kind {
            case "turn": (running, asked) = (item.id, false)
            case "user": asked = item.state != "waiting"
            case "text" where asked && item.turn == running:
                found.insert(item.id)
                asked = false
            default: break
            }
        }
        return found
    }

    /// That the conversation was compacted here.
    private static func compacts(_ item: ChatItem) -> Bool { item.kind == "note" && item["of"]?.string == "compact" }

    /// A finished thought of under five seconds: no work of its own.
    private static func quick(_ item: ChatItem) -> Bool {
        item.kind == "thought" && !item.open && (item["ms"]?.int ?? 0) < 5000
    }

    /// Waiting messages, in the order they will go.
    var queued: [ChatItem] {
        if over { return [] }
        // One changed here is in the field, or on its way back.
        let away =
            outbox.flatMap { [$0.instead, $0.edits] }.compactMap(\.self)
            + [editing].compactMap { $0?.isAway == true ? $0?.id : nil }
        let order = (state?.queue ?? []).filter { !away.contains($0) }
        return order.compactMap { id in items.first { $0.id == id } }
    }

    /// Nothing more is said here: a followed conversation ended, or its
    /// program did.
    var over: Bool { gone || phase == "ended" }

    /// What the person wrote that waited, or was not taken, when the
    /// conversation ended: readable as not sent, never lost with it.
    var unsent: [ChatItem] {
        over ? items.filter { $0.kind == "user" && ($0.state == "waiting" || $0.state == "failed") } : []
    }
}

extension ChatFeed {
    /// Busy with a turn, as the desktop counts it: a running turn, or a
    /// phase that ends in one.
    var busy: Bool { works || ["asking", "starting"].contains(state?.phase ?? "") }

    /// Something of it runs that ends: a turn, or what its phase names.
    var works: Bool {
        items.contains { $0.kind == "turn" && $0["end"] == nil }
            || ["working", "compacting", "stopping"].contains(state?.phase ?? "")
    }

    /// Its agent reads a message while it works.
    var steers: Bool { state?.can.contains("steer") == true }

    /// Whether its turn goes on through a change of form: its agent's own
    /// program joins the conversation where it is, as Codex's does.
    var keepsItsTurn: Bool { state?.can.contains("terminal") == true }

    /// Goes on as the agent's own program in the Terminal ("terminal") or
    /// back as a chat. A turn that runs is stopped first, as on the desktop,
    /// unless it goes on through it.
    func continueAs(_ form: String) {
        Task {
            // From the menu of its tab it is opened only now.
            for _ in 0..<100 where reaches && !ready { try? await Task.sleep(for: .milliseconds(100)) }
            guard acts() else { return }
            do {
                if form == "terminal" && busy && !keepsItsTurn {
                    try await session.request(["do": "stop"], again: false)
                    for _ in 0..<100 where busy { try await Task.sleep(for: .milliseconds(100)) }
                }
                try await session.request(["do": "form", "form": form], again: false)
            } catch ChatFailure.refused(let words) {
                problemWithSend = words
            } catch {}
        }
    }
}

extension Terminal {
    /// The chat this Terminal's program holds, as the computer names it.
    var chatID: String? { host?.layout.chats[id] }

    /// The form of the chat it holds: "chat" covers the Terminal, "terminal"
    /// shows the agent's own program in it. Until the chat says, a chat.
    var chatForm: String? {
        guard chatID != nil else { return nil }
        return chatFeed().state?.form ?? "chat"
    }

    /// Whether the chat it holds goes on through a change of form, a turn
    /// and all.
    var chatFeedKeepsItsTurn: Bool { chatID != nil && chatFeed().keepsItsTurn }
}

/// How much of the agent's work a chat shows, one choice for every chat on
/// this phone, as the window's "Chats show".
enum ChatShows: String, CaseIterable, Identifiable {
    case everything, hide, messages
    case answers = "last-answers"
    var id: Self { self }
    /// What was said alone: no step has a line.
    var saidOnly: Bool { self == .messages || self == .answers }

    static let key = "chat-shows"
    static let changed = Notification.Name("chat-shows")

    /// Chosen for every chat at once.
    static func choose(_ shows: ChatShows) {
        UserDefaults.standard.set(shows.rawValue, forKey: key)
        NotificationCenter.default.post(name: changed, object: nil)
    }
    /// Hide What Worked, where nothing was chosen: a phone's height is short.
    static var current: ChatShows {
        UserDefaults.standard.string(forKey: key).flatMap(ChatShows.init(rawValue:)) ?? .hide
    }

    var title: LocalizedStringResource {
        switch self {
        case .everything: "All Steps"
        case .hide: "Hide What Worked"
        case .messages: "Messages Only"
        case .answers: "Last Answers Only"
        }
    }

    /// What it does, before it is chosen.
    var about: LocalizedStringResource {
        switch self {
        case .everything: "Every step, thought and plan."
        case .hide: "Steps that went well fold into one line. What failed, runs or asks stays."
        case .messages: "What you and the agent said. A finished turn has no line."
        case .answers: "Of each turn only its last answer. What runs, failed or asks stays."
        }
    }
}

/// The chat's own sheets.
enum ChatSheet: Identifiable, Equatable {
    case panel(ChatPanel)
    case about, running, continueWith, access, shows, note
    /// What the plans of its computer's accounts have left.
    case usage
    /// Who else goes on with a conversation whose own agent cannot, and the models it can choose from.
    case elsewhere, model
    /// What ran in a turn, by its id, and all that one step printed, by its own.
    case ran(String), output(String)
    /// A long paste in the field, and what a choice of the question would look like.
    case pasted(UUID), choice(ChatPreview.Look)
    /// The form that a server asks to be filled in, by its card.
    case form(String)
    /// Before all of the chat goes on elsewhere.
    case carry(ChatCarryAsk)
    var id: String {
        switch self {
        case .panel(let panel): "panel-" + panel.rawValue
        case .ran(let turn): "ran-" + turn
        case .output(let step): "output-" + step
        case .pasted(let file): "pasted-" + file.uuidString
        case .choice(let look): "choice-" + look.ask
        case .form(let ask): "form-" + ask
        case .carry(let ask): "carry-" + ask.id
        case .access: "access"
        case .shows: "shows"
        case .usage: "usage"
        case .note: "note"
        case .about: "about"
        case .running: "running"
        case .continueWith: "continue"
        case .elsewhere: "elsewhere"
        case .model: "model"
        }
    }
}

extension ChatFeed {
    /// The conversation's kept questions, read once its computer names it.
    func takeUpQuestions(chat: String) {
        let before = questionsKey, key = ChatWriting.questions + chat
        guard key != before else { return }
        questionsKey = key
        stopLingering()
        askedLast = nil
        let kept = UserDefaults.standard.data(forKey: key).flatMap { try? JSONDecoder().decode(QuestionBook.self, from: $0) }
        // Those of the conversation before are not asked in this one.
        if kept != nil || before != nil { questions = kept ?? QuestionBook() }
    }

    fileprivate func keepQuestions() {
        guard let questionsKey, !writing.isGone else { return }
        if questions == QuestionBook() {
            UserDefaults.standard.removeObject(forKey: questionsKey)
        } else if let data = try? JSONEncoder().encode(questions) {
            UserDefaults.standard.set(data, forKey: questionsKey)
            writing.keepHome()
        }
    }

    /// What the chat said may have brought a question, or ended the one that
    /// was asked. That is so whether or not a view of the chat is in sight.
    private func followQuestion() {
        let asked = state?.asks.lazy.compactMap { id in self.items.first { $0.id == id && $0.state == "open" } }
            .first { $0["of"]?.string == "choose" }
        if let asked {
            if asked.id != questions.ask || lingerEnd != nil { asking(asked) }
            askedLast = asked
        } else if questions.ask != nil {
            notAsking()
        }
        followForms()
        followKeys()
        followAround()
        followMoving()
    }

    /// The question the agent asks now: what was chosen and written for it
    /// comes with it, whatever its id. Another that was asked makes way.
    func asking(_ item: ChatItem) {
        guard let print = QuestionBook.print(item) else { return }
        stopLingering()
        if questions.ask != item.id, !answered(questions.ask), questions.print != print {
            put(questions.leave(field: draft))
        }
        let field = questions.asked(id: item.id, print: print, field: draft)
        takeUpFiles()
        if field != draft {
            draft = field
            if fieldNote == QuestionBook.moved { fieldNote = nil }
            typed()
        }
    }

    /// The question followed is no longer asked: answered, or with an answer
    /// on its way, it goes; else it stays in sight for a moment, and if it
    /// does not come back its words go into the field.
    private func notAsking() {
        if questions.sent || answered(questions.ask) { return questionWent() }
        guard lingerEnd == nil else { return }
        lingering = askedLast.flatMap { $0.id == questions.ask ? $0 : nil }
        lingerEnd = Task { [weak self] in
            try? await Task.sleep(for: .seconds(QuestionBook.linger))
            if !Task.isCancelled { self?.questionWent() }
        }
    }

    /// The one that was asked will not come back: the book is done with it,
    /// and what was written for it is in the field.
    private func questionWent() {
        stopLingering()
        put(questions.leave(field: draft))
        leaveFiles()
        takeAside()
    }

    /// The conversation is over, or its Terminal gone, and no question of it
    /// comes back. One whose answer is on its way keeps it: that may be given
    /// up yet.
    func questionsEnd() { if !questions.sent { questionWent() } }

    private func stopLingering() {
        lingerEnd?.cancel()
        lingerEnd = nil
        lingering = nil
    }

    /// Whether the chat told this question as answered: then the book is
    /// done with it.
    private func answered(_ id: String?) -> Bool {
        guard let item = items.first(where: { $0.id == id }), item.state == "answered" else { return false }
        put(questions.answered(item, field: draft))
        dropFiles(given: item)
        leaveFiles()
        takeAside()
        return true
    }

    /// Words for a question that went, as the book put them in the field.
    func put(_ next: (field: String, moved: Bool)) {
        guard next.moved else { return }
        draft = next.field
        fieldNote = QuestionBook.moved
        typed()
    }
}
