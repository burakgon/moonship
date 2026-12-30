import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// A chat in Terminal 5 of a scripted computer: it takes what it is asked,
/// but for what a test makes it refuse or leave without an answer.
@MainActor final class ScriptedChat {
    let fleet: Fleet
    let host: Computer
    private(set) var terminal: Terminal
    let chat: String
    /// What its program says hello as. One that follows a conversation has a
    /// name of its own each time it starts.
    private var program = ""
    /// Which run of it that is: one that started anew tells all of the conversation anew.
    private(set) var epoch = ""
    /// What went of the conversation while nobody was there: said to who names what they have.
    private var went = [String]()
    private let follows: Bool
    /// The agent whose chat it is, and the name it goes by.
    private let agent: (id: String, name: String)
    /// Where the agent works.
    var folder = "/shop"
    private(set) var computer: ScriptedComputer
    /// What the chat was asked, in order.
    private(set) var asked = [[String: Any]]()
    /// The words it refuses with, by what is asked of it, and what it says
    /// helps there.
    var refuses = [String: String](), offers = [String: String]()
    /// What it is asked and leaves without an answer.
    var holds = Set<String>()
    /// What more its program says hello with.
    var hello = [String: Any]()
    /// What more an answer says, by what is asked: "find", "find u5" for what is before that one, "page a" for what
    /// lies in that step and "item a" for that one.
    var answers = [String: String]()
    /// What the agents ask that its own began: answered here, and no card of its own.
    var helpersAsk = Set<String>()
    /// It tells who names what they have only this that changed since, as a chat's program does.
    var changed: [[String: Any]]? { didSet { open() } }
    /// The draft it keeps, as its program tells it: at each hello, and to
    /// all that show it as one of them writes it.
    private(set) var draft: [String: Any]?
    /// The conversation, what the agent asks and what waits in the queue.
    private(set) var items = [[String: Any]]()
    private(set) var asks = [String](), queue = [String]()
    /// Which part of the conversation it says it tells, where it tells finished turns
    /// folded.
    var part: [String: Any]?
    /// A turn is at work: what is said waits for its end.
    var working = false
    /// Why what waits does not go by itself.
    private(set) var held: String?
    /// What it took of files, by their ids: how many bytes of each, and its name.
    private(set) var files = [String: Int](), named = [String: String]()
    private var taken = [String: String]()
    private var reached = true
    var can = ["queue", "steer", "draft", "move", "rewind", "stop"]
    /// What can be chosen in it: its modes.
    var options = [[String: Any]]()
    private var clock = 1
    /// How the chat looks: set before it comes into sight.
    var theme = Theme.dark
    private(set) var window: UIWindow?
    private var before: UIWindow?
    /// The page shown over the chat, where a test shows one: what is looked
    /// for is on it, not under it.
    private weak var page: UIViewController?
    private var sight: UIView? { page?.view ?? window }

    var feed: ChatFeed { terminal.chatFeed() }
    /// The words this phone keeps for the conversation.
    var kept: String { UserDefaults.standard.string(forKey: "chat-draft-" + chat) ?? "" }

    /// `follows`: the conversation goes on in the Terminal's own program.
    /// `named`: the computer names it already as its Terminal comes to front.
    /// `computer`: one of the computers of `fleet`, where its Terminal is not in front yet.
    /// `chat`: the one of another, as a second window of the app has it open.
    init(
        follows: Bool = false, named: Bool = true, agent: (id: String, name: String) = ("claude", "Claude Code"),
        in fleet: Fleet? = nil, on there: ScriptedComputer? = nil, chat: String? = nil
    ) async throws {
        let chat = chat ?? UUID().uuidString.replacing("-", with: "").lowercased()
        self.chat = chat
        self.follows = follows
        self.agent = agent
        self.fleet = fleet ?? Fleet(windows: ProfileWindows())
        ChatFeed.turning = .zero
        computer = if let there { there } else { try await ScriptedComputer([:]) }
        host = computer.host
        terminal = Terminal(id: 5, host: host)
        host.terminals[5] = terminal
        host.layout.rows = [.terminal(1), .terminal(5)]
        if named { if follows { host.layout.talks[5] = chat } else { host.layout.chats[5] = chat } }
        if there == nil {
            self.fleet.computers = [host]
            self.fleet.focused = host.id
            self.fleet.compactColumn = .detail
            host.select(5)
        }
        start()
        open()
    }

    private func start() {
        program = follows ? UUID().uuidString : chat
        (epoch, went) = (UUID().uuidString, [])
    }

    private func open() {
        let went = went.filter { id in !items.contains { $0["id"] as? String == id } }
        let all =
            [
                line(
                    [
                        "hello": 1, "chat": program, "epoch": epoch, "agent": agent.id, "name": agent.name,
                        "folder": folder,
                    ].merging(part.map { ["part": $0] } ?? [:]) { $1 }.merging(hello) { $1 })
            ]
            + (items.isEmpty ? [] : [line(["n": 0, "set": items])]) + (went.isEmpty ? [] : [line(["n": 0, "gone": went])])
            + (draft.map { [line(["n": 0, "draft": $0])] } ?? [])
            + [line(["n": 0, "state": state]), #"{"ready":true,"n":0}"#]
        computer.chats[5] = changed == nil ? all : []
        computer.talk = { [weak self] _, line in
            guard let self else { return [] }
            guard let changed, line["hello"] != nil else { return answer(line) }
            guard (line["since"] as? [String: Any])?["epoch"] as? String == epoch else { return all }
            return [all[0], self.line(["n": 0, "set": changed])] + all.suffix(2)
        }
    }

    private var state: [String: Any] {
        [
            "phase": asks.isEmpty ? working ? "working" : "quiet" : "asking", "can": can, "form": "chat", "asks": asks,
            "queue": queue, "options": options,
        ].merging(held.map { ["held": $0] } ?? [:]) { $1 }.merging(plan) { $1 }
    }

    /// What waits is held, or not any more.
    func hold(_ why: String?) {
        held = why
        open()
        if reached { say(line(["n": 0, "state": state])) }
    }

    /// How its plan stands, as its state tells it.
    private var plan = [String: Any]()
    func plan(_ told: [String: Any]) {
        plan = told
        open()
        if reached { say(line(["n": 0, "state": state])) }
    }

    private func answer(_ line: [String: Any]) -> [String] {
        guard let key = line["key"] as? String, let what = line["do"] as? String else { return [] }
        asked.append(line)
        if holds.contains(what) { return [] }
        if let why = refuses[what] { return [refusal(key, why, offers[what])] }
        // The same key again gives the same answer, and does nothing twice.
        if let answer = taken[key] { return [answer] }
        let ids = ["before", "in", "id"].compactMap { line[$0] as? String }
        let one = ids.lazy.compactMap { [answers] in answers[what + " " + $0] }.first
        var more = (one ?? answers[what]).map { "," + $0 } ?? "", told = [String]()
        switch what {
        case "draft": told = [keep(line, by: UIDevice.current.name)]
        // Each page by its file: "visual a.html".
        case "visual": if let page = answers["visual \(line["file"] ?? "")"] { more = "," + page }
        case "send":
            let instead = line["instead"] as? String
            if let instead, !notSent(instead) { return [refusal(key, "It was sent again already, or dismissed.")] }
            told = [sent(line, key)] + (instead.map { [gone($0)] } ?? [])
        case "drop" where notSent(line["id"] as? String) || unread(line["id"] as? String):
            told = [gone(line["id"] as? String ?? "")]
        case "drop", "edit":
            guard let id = line["id"] as? String, let at = queue.firstIndex(of: id) else {
                let there = items.contains { $0["id"] as? String == line["id"] as? String }
                return [refusal(key, there ? "It is not waiting any more." : "There is no such message.")]
            }
            told = [what == "drop" ? dropped(id, at) : tell(id) { $0["text"] = line["text"] }]
        case "move":
            guard let id = line["id"] as? String, let at = queue.firstIndex(of: id), let place = line["place"] as? Int
            else { return [refusal(key, "It is not waiting any more.")] }
            queue.remove(at: at)
            queue.insert(id, at: min(place, queue.count))
            open()
            told = [self.line(["n": 0, "state": state])]
        case "answer" where helpersAsk.remove(line["ask"] as? String ?? "") != nil: break
        case "answer":
            guard let id = line["ask"] as? String, asks.contains(id) else { return [refusal(key, "It was withdrawn.")] }
            var given = line.filter { ["choice", "answers", "words", "notes", "form"].contains($0.key) }
            given["by"] = UIDevice.current.name
            // Of keys their names alone are told.
            if let keys = line["secret"] as? [String: String] { given["secret"] = keys.keys.sorted() }
            given["files"] = (line["files"] as? [String: [String]])?.mapValues { $0.map { ["name": named[$0] ?? $0] } }
            told = [unask(id, as: "answered", given)]
        case "file":
            clock += 1
            (files["f\(clock)"], named["f\(clock)"]) = (0, line["name"] as? String)
            more += #","file":"f\#(clock)""#
        case "part":
            guard let id = line["file"] as? String,
                let data = (line["data"] as? String).flatMap({ Data(base64Encoded: $0) })
            else { return [refusal(key, "There is no such file.")] }
            files[id, default: 0] += data.count
        default: break
        }
        let answer = #"{"re":"\#(key)"\#(more)}"#
        taken[key] = answer
        return told + [answer]
    }

    private func refusal(_ key: String, _ why: String, _ offer: String? = nil) -> String {
        line(["re": key, "error": why].merging(offer.map { ["offer": $0] } ?? [:]) { $1 })
    }

    // MARK: The conversation

    /// What was said in it so far, in the order it is told.
    func begin(with said: [[String: Any]]) {
        items = said.enumerated().map { ["at": $0.offset + 1].merging($0.element) { $1 } }
        clock = items.count + 1
        open()
        if reached { say(line(["n": 0, "set": items, "state": state])) }
    }

    /// A message was sent: it begins a turn, or waits, at its place where it
    /// names one.
    private func sent(_ message: [String: Any], _ key: String) -> String {
        clock += 1
        var item: [String: Any] = [
            "id": "u\(clock)", "kind": "user", "at": clock, "text": message["text"] ?? "", "key": key,
            "files": (message["files"] as? [Any] ?? []).map {
                $0 as? [String: Any] ?? ["name": $0, "path": "/shop/up/\($0)"]
            },
        ]
        if message["hold"] as? Bool == true { held = held ?? "Paused since you stopped it." }
        if working || !asks.isEmpty || held != nil {
            item["state"] = "waiting"
            queue.insert("u\(clock)", at: min(message["place"] as? Int ?? queue.count, queue.count))
        }
        items.append(item)
        open()
        return line(["n": 0, "set": [item], "state": state])
    }

    private func dropped(_ id: String, _ at: Int) -> String {
        queue.remove(at: at)
        // Nothing is held where nothing waits.
        if queue.isEmpty { held = nil }
        return gone(id)
    }

    private func gone(_ id: String) -> String {
        items.removeAll { $0["id"] as? String == id }
        open()
        return line(["n": 0, "gone": [id], "state": state])
    }

    /// Whether that is a message that was not sent, or that may have arrived.
    private func notSent(_ id: String?) -> Bool {
        items.contains { $0["id"] as? String == id && ["failed", "unsure"].contains($0["state"] as? String) }
    }

    /// Whether the agent has that message, and has not read it.
    private func unread(_ id: String?) -> Bool {
        items.contains { $0["id"] as? String == id && $0["unread"] as? Bool == true }
    }

    private func tell(_ id: String, _ change: (inout [String: Any]) -> Void) -> String {
        guard let at = items.firstIndex(where: { $0["id"] as? String == id }) else { return line(["n": 0]) }
        change(&items[at])
        open()
        return line(["n": 0, "set": [items[at]], "state": state])
    }

    /// These of the conversation wait, in this order.
    func queues(_ ids: [String]) {
        queue = ids
        open()
        if reached { say(line(["n": 0, "state": state])) }
    }

    /// The words of what waits, in the order it goes.
    var waiting: [String] {
        queue.compactMap { id in items.first { $0["id"] as? String == id }?["text"] as? String }
    }

    /// A message waits while the agent works.
    func wait(_ words: String, files: [[String: Any]] = []) async throws -> ChatItem {
        working = true
        clock += 1
        let id = "u\(clock)"
        items.append([
            "id": id, "kind": "user", "at": clock, "text": words, "files": files, "state": "waiting", "key": id,
        ])
        queue.append(id)
        open()
        say(line(["n": 0, "set": [items[items.count - 1]], "state": state]))
        try await until { self.feed.queued.contains { $0.id == id } }
        return try #require(feed.queued.first { $0.id == id })
    }

    /// The turn ended: the first that waits goes to the agent.
    func next() {
        guard let id = queue.first else { return }
        queue.removeFirst()
        let told = tell(id) { $0["state"] = nil }
        if reached { say(told) }
    }

    /// The agent asks: its card stands over the field. `over`: in the same
    /// breath it asks another no more, which is told as it is `now`.
    func ask(_ card: [String: Any], over before: String? = nil, now state: String = "open") async throws -> ChatItem {
        clock += 1
        let card = ["kind": "ask", "state": "open", "at": clock].merging(card) { $1 }, id = card["id"] as? String ?? ""
        items.removeAll { $0["id"] as? String == id }
        for at in items.indices where items[at]["id"] as? String == before { items[at]["state"] = state }
        items.append(card)
        asks.removeAll { $0 == before }
        asks.append(id)
        open()
        let set = items.filter { $0["id"] as? String == before } + [card]
        say(line(["n": 0, "set": set, "state": self.state]))
        try await until { self.feed.items.contains { $0.id == id } && self.feed.state?.asks.contains(id) == true }
        return try #require(feed.items.first { $0.id == id })
    }

    /// It asks that no more: withdrawn, or answered elsewhere, with what was given there.
    func withdraw(_ id: String, as state: String = "gone", _ given: [String: Any]? = nil) {
        let told = unask(id, as: state, given)
        if reached { say(told) }
    }

    /// One of the conversation is there no more.
    func takeAway(_ id: String) {
        items.removeAll { $0["id"] as? String == id }
        went.append(id)
        open()
        if reached { say(line(["n": 0, "gone": [id], "state": state])) }
    }

    /// The conversation goes on: what is before `id` is told no more.
    func forget(before id: String) {
        items = Array(items.drop { $0["id"] as? String != id })
        open()
    }

    /// The chat's word to the last of what it was asked and has not
    /// answered (`holds`): taken, with what it has to say to it (`answers`),
    /// or why not.
    func reply(to what: String, refusing why: String? = nil) {
        guard let key = asked(what).last?["key"] as? String else { return }
        let more = answers[what].map { "," + $0 } ?? ""
        say(why.map { refusal(key, $0) } ?? #"{"re":"\#(key)"\#(more)}"#)
    }

    private func unask(_ id: String, as state: String, _ given: [String: Any]? = nil) -> String {
        asks.removeAll { $0 == id }
        return tell(id) {
            $0["state"] = state
            $0["answer"] = given
        }
    }

    /// Its program keeps the draft one of them wrote, and tells all of it.
    private func keep(_ written: [String: Any], by: String) -> String {
        clock += 1
        var next: [String: Any] = ["text": written["text"] ?? "", "at": clock, "by": by]
        for name in ["quotes", "files"] { next[name] = written[name] }
        draft = next
        open()
        return line(["n": 0, "draft": next])
    }

    /// The field is written in at the desk.
    func desk(_ words: String, _ more: [String: Any] = [:]) {
        let told = keep(["text": words].merging(more) { $1 }, by: "MacBook")
        if reached { say(told) }
    }

    /// The program that runs it started anew, and has no draft.
    func forget() {
        draft = nil
        open()
    }

    /// The Terminal goes on with another conversation: its program says
    /// hello anew.
    func helloAgain() {
        start()
        open()
        for line in computer.chats[5] ?? [] { say(line) }
    }

    private func line(_ object: [String: Any]) -> String {
        String(
            decoding: (try? JSONSerialization.data(withJSONObject: object, options: .sortedKeys)) ?? Data(),
            as: UTF8.self)
    }

    /// What it was asked to do of this kind.
    func asked(_ what: String) -> [[String: Any]] { asked.filter { $0["do"] as? String == what } }

    func say(_ line: String) { computer.say(line, in: 5) }
    func until(_ done: () -> Bool, _ place: SourceLocation = #_sourceLocation) async throws {
        try await computer.until(done, place)
    }

    /// The computer is out of reach.
    func lose() {
        reached = false
        computer.stop()
        host.bridge = nil
        host.state = .suspended
        feed.attach(nil)
    }

    /// The chat is there, over another connection where one was lost.
    func reach() async throws {
        if !reached { computer = try await ScriptedComputer(computer.answers, host: host) }
        reached = true
        open()
        feed.attach(host.bridge)
        try await until { self.feed.session.ready }
    }

    /// Its computer is dialled, and has not greeted yet (`greet`).
    func dial() async throws {
        computer = try await ScriptedComputer(computer.answers, host: host, greets: false)
        reached = true
        open()
        feed.attach(host.bridge)
    }
    func greet() async throws { try await computer.greet() }

    /// The computer is reached again and tells what is open there, over
    /// another connection where one was lost. That opens no chat. `closed`:
    /// this one's tab was closed there.
    func back(closed: Bool = false) async throws {
        if !reached { computer = try await ScriptedComputer(computer.answers, host: host) }
        reached = true
        open()
        var layout = host.layout
        if closed {
            layout.rows = [.terminal(1)]
            layout.chats[5] = nil
            layout.talks[5] = nil
        }
        host.accept(layout)
    }

    /// The app closed and was started again: only what is kept on the phone
    /// is there. `goesOn`: the chat's program is the same as before.
    func startAnew(goesOn: Bool = false) {
        shown.terminal = nil
        lose()
        // What was under way ended with the app, which did nothing more.
        feed.ended = true
        feed.session.giveUp(CancellationError())
        ChatWriting.read[chat] = nil
        ChatOutbox.held = [:]
        if !goesOn { start() }
        terminal = Terminal(id: 5, host: host)
        host.terminals[5] = terminal
    }

    /// The chat comes into sight, as its tab is chosen; `field`: with the field to write in; `ready`: once its
    /// computer has told all of it.
    func appear(field: Bool = true, ready: Bool = true) async throws {
        host.select(5)
        let scene = try await scene()
        if window == nil {
            before = scene.keyWindow
            window = UIWindow(windowScene: scene)
            // How much faster than for a person a sheet comes up and a page goes.
            window?.layer.speed = 20
        }
        shown.terminal = terminal
        if window?.rootViewController == nil {
            window?.rootViewController = UIHostingController(
                rootView: Pane(host: host, shown: shown)
                    .environment(fleet).environment(Preferences.shared).environment(\.theme, theme))
        }
        window?.makeKeyAndVisible()
        try await until { (self.field != nil || !field) && (self.feed.ready || !ready) }
        try await Task.sleep(for: .milliseconds(100))
    }

    /// Presses a control of the chat in sight, as VoiceOver does, once it
    /// takes a press: one of a card, once that has stood for a moment.
    func press(_ id: String, _ place: SourceLocation = #_sourceLocation) async throws {
        if id.hasPrefix("ask-") || id.hasPrefix("chat-going-") { try await until({ self.stands }, place) }
        _ = try await press(place) { Self.name(of: $0) == id }
    }

    /// Presses one at once. Whether its card had stood for a moment by then,
    /// as on a busy computer.
    func pressEarly(_ id: String, _ place: SourceLocation = #_sourceLocation) async throws -> Bool {
        try await press(place) { Self.name(of: $0) == id }
    }

    /// Presses one that is there and takes no press.
    func pressDim(_ id: String) {
        Self.heard
        _ = Self.element(in: sight) { Self.name(of: $0) == id }?.accessibilityActivate()
    }

    /// The card in front takes a press.
    private var stands: Bool {
        guard let card = feed.asked ?? feed.lingering else { return feed.stood == stopped }
        return feed.stood == feed.stand(card)
    }
    /// How the feed names the plan that is used up, as it stands now.
    private var stopped: String {
        let stop = feed.state.flatMap { PlanStop(state: $0.fields) }
        return ChatBlocked.stand(stop?.caseAt(UInt64(Date.now.timeIntervalSince1970)))
    }

    /// Whether a control of that name is in sight.
    func shows(_ id: String) -> Bool {
        Self.heard
        return Self.element(in: sight) { Self.name(of: $0) == id } != nil
    }

    /// What a control says of itself.
    func label(_ id: String) -> String? {
        Self.heard
        return Self.element(in: sight) { Self.name(of: $0) == id }?.accessibilityLabel
    }

    /// Where a control stands on the screen. A view is asked itself: to
    /// VoiceOver it may say that it stands nowhere as the app has just begun.
    func frame(_ id: String) -> CGRect? {
        Self.heard
        let found = Self.element(in: sight) { Self.name(of: $0) == id }
        if let view = found as? UIView { return UIAccessibility.convertToScreenCoordinates(view.bounds, in: view) }
        return found?.accessibilityFrame
    }

    /// Where the first that says these words stands.
    func frame(saying words: String) -> CGRect? {
        Self.heard
        let says = { (element: NSObject) in
            element.isAccessibilityElement && element.accessibilityLabel?.contains(words) == true
        }
        return Self.element(in: sight, says)?.accessibilityFrame
    }

    /// Whether words that are looked for light up in what is in sight.
    var isLit: Bool {
        func lit(_ view: UIView) -> Bool {
            (view as? ChatStepMark.Mark)?.step == ChatStepMark.words || view.subviews.contains(where: lit)
        }
        return sight.map(lit) ?? false
    }

    /// Whether the window says these words to VoiceOver, by themselves or
    /// among others.
    func reads(_ words: String) -> Bool {
        Self.heard
        return Self.element(in: sight) { $0.accessibilityLabel?.contains(words) == true } != nil
    }

    /// Whether what says these words is a control to VoiceOver.
    func isButton(_ words: String) -> Bool {
        Self.heard
        return Self.element(in: sight) {
            $0.isAccessibilityElement && $0.accessibilityLabel?.contains(words) == true
        }?.accessibilityTraits.contains(.button) == true
    }

    /// The sheet over the chat.
    var sheet: UISheetPresentationController? {
        window?.rootViewController?.presentedViewController?.sheetPresentationController
    }

    /// Presses the sign at the end of that sheet's bar, once it takes a press.
    func confirm(_ place: SourceLocation = #_sourceLocation) async throws {
        func page(_ of: UIViewController?) -> UINavigationController? {
            (of as? UINavigationController) ?? of?.children.lazy.compactMap(page).first
        }
        var sign: UIBarButtonItem? {
            page(sheet?.presentedViewController)?.topViewController?
                .navigationItem.trailingItemGroups.last?.barButtonItems.last
        }
        try await until({ sign?.isEnabled == true }, place)
        let pressed = try #require(sign, sourceLocation: place)
        _ = pressed.target?.perform(pressed.action, with: pressed)
        try await Task.sleep(for: .milliseconds(60))
    }

    /// What these words scroll in, on that sheet where there is one: the
    /// conversation under it may say them, too.
    func scroll(over words: String) -> UIScrollView? {
        Self.heard
        return Self.element(in: sheet?.presentedView ?? sight) {
            $0 is UIScrollView && Self.element(in: $0) { $0.accessibilityLabel?.contains(words) == true } != nil
        } as? UIScrollView
    }

    /// The same for one that has only what VoiceOver says of it.
    func press(label: String, _ place: SourceLocation = #_sourceLocation) async throws {
        _ = try await press(place) { $0.isAccessibilityElement && $0.accessibilityLabel == label }
    }

    private func press(_ place: SourceLocation, _ meant: (NSObject) -> Bool) async throws -> Bool {
        Self.heard
        var control: NSObject?
        _ = try await comes {
            control = Self.element(in: sight, meant)
            if control?.accessibilityTraits.contains(.notEnabled) != false { control = nil }
            return control != nil
        }
        let found = try #require(control, "\(names)", sourceLocation: place)
        let stood = stands
        _ = found.accessibilityActivate()
        try await Task.sleep(for: .milliseconds(60))
        return stood
    }

    static func name(of element: NSObject) -> String? {
        let named = #selector(getter: UIAccessibilityIdentification.accessibilityIdentifier)
        guard element.responds(to: named) else { return nil }
        return element.perform(named)?.takeUnretainedValue() as? String
    }

    /// What a view or an element says is in it.
    static func inside(_ element: NSObject) -> [NSObject] {
        var inside = (element.accessibilityElements ?? []).compactMap { $0 as? NSObject }
        let views = (element as? UIView)?.subviews ?? []
        // A view that says nothing of its own counts what its views say, down to the last, at every depth.
        if inside.isEmpty, views.isEmpty {
            let count = element.accessibilityElementCount()
            if count > 0, count < 10_000 {
                inside = (0..<count).compactMap { element.accessibilityElement(at: $0) as? NSObject }
            }
        }
        return inside + views
    }

    /// The first of what is in it that is meant. Each is looked at once: what a view holds for VoiceOver is mostly
    /// among its views as well, and so at every depth.
    static func element(in element: NSObject?, _ meant: (NSObject) -> Bool) -> NSObject? {
        var met = Set<ObjectIdentifier>(), kept = [NSObject]()
        func find(_ element: NSObject) -> NSObject? {
            // A row that went is kept, hidden, for the next one.
            guard (element as? UIView)?.isHidden != true, met.insert(ObjectIdentifier(element)).inserted else {
                return nil
            }
            kept.append(element)
            if meant(element) { return element }
            for inner in inside(element) { if let found = find(inner) { return found } }
            return nil
        }
        return element.flatMap(find)
    }

    private var names: String {
        var found = [String]()
        _ = Self.element(in: sight) {
            found.append("\(type(of: $0))" + (Self.name(of: $0).map { " " + $0 } ?? ""))
            return false
        }
        return "\(found.count): " + found.suffix(120).joined(separator: ", ")
    }

    /// SwiftUI says what its views are only while something listens for it.
    static let heard: Void = {
        let library = dlopen("/usr/lib/libAccessibility.dylib", RTLD_NOW)
        for name in ["_AXSSetAutomationEnabled", "_AXSApplicationAccessibilitySetEnabled"] {
            guard let set = dlsym(library, name) else { continue }
            unsafeBitCast(set, to: (@convention(c) (Int32) -> Void).self)(1)
        }
    }()

    /// Shows a page of the chat over it, with what the window tells its
    /// pages, in place of the one shown before.
    func show(_ page: some View) async throws {
        window?.rootViewController?.dismiss(animated: false)
        try await until { self.window?.rootViewController?.presentedViewController == nil }
        let page = NavigationStack { page.opensWorkPages() }
            .environment(fleet).environment(Preferences.shared).environment(\.theme, theme)
        let shown = UIHostingController(rootView: page)
        window?.rootViewController?.present(shown, animated: false)
        self.page = shown
        try await until { !shown.isBeingPresented }
    }

    /// The page shown over the chat is left.
    func leavePage() async throws {
        window?.rootViewController?.dismiss(animated: false)
        try await until { self.window?.rootViewController?.presentedViewController == nil }
        page = nil
    }

    /// How far into the words the caret stands, where the keyboard writes.
    var caret: Int? {
        func writing(in view: UIView) -> UITextInput? {
            if view.isFirstResponder { return view as? UITextInput }
            for inner in view.subviews { if let found = writing(in: inner) { return found } }
            return nil
        }
        guard let input = sight.flatMap(writing), let at = input.selectedTextRange?.end else { return nil }
        return input.offset(from: input.beginningOfDocument, to: at)
    }

    /// Does what VoiceOver offers on the words that say this.
    func act(_ name: String, on words: String, _ place: SourceLocation = #_sourceLocation) async throws {
        Self.heard
        func offered(_ element: NSObject) -> UIAccessibilityCustomAction? {
            element.accessibilityCustomActions?.first { $0.name == name }
        }
        func found() -> UIAccessibilityCustomAction? {
            Self.element(in: sight) { $0.accessibilityLabel?.contains(words) == true && offered($0) != nil }
                .flatMap(offered)
        }
        try await until({ found() != nil }, place)
        let action = try #require(found(), sourceLocation: place)
        _ = action.actionHandler?(action)
        try await Task.sleep(for: .milliseconds(60))
    }

    /// Whether a control of that name is there and takes a press.
    func takes(_ id: String) -> Bool {
        Self.heard
        return Self.element(in: sight) { Self.name(of: $0) == id }?.accessibilityTraits.contains(.notEnabled) == false
    }

    /// Another tab is in front: the chat's view goes, as a pane lets it go.
    func leave() async throws {
        host.select(1)
        shown.terminal = nil
        try await until { self.field == nil }
        try await Task.sleep(for: .milliseconds(100))
    }

    /// The tab a pane shows.
    @MainActor @Observable final class Shown {
        var terminal: Terminal?
        var phase = ScenePhase.active
    }
    private let shown = Shown()
    /// How the chat's window stands: in front, or put to the back.
    var phase: ScenePhase {
        get { shown.phase }
        set { shown.phase = newValue }
    }

    private struct Pane: View {
        let host: Computer
        let shown: Shown

        var body: some View {
            if let terminal = shown.terminal {
                ChatView(host: host, terminal: terminal, feed: terminal.chatFeed(), alone: true)
                    .id(ObjectIdentifier(terminal)).environment(\.scenePhase, shown.phase)
            } else {
                Color.clear
            }
        }
    }

    /// The field on the screen.
    var field: UITextView? {
        // Each view once: a lazy search asks for each found one again, at every depth.
        func find(in view: UIView?) -> UITextView? {
            if let found = view as? UITextView { return found }
            for inner in view?.subviews ?? [] { if let found = find(in: inner) { return found } }
            return nil
        }
        return find(in: window)
    }

    private func scene() async throws -> UIWindowScene {
        for _ in 0..<200 {
            if let scene = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).first {
                return scene
            }
            try await Task.sleep(for: .milliseconds(50))
        }
        return try #require(nil, "No window scene after ten seconds.")
    }

    func end() {
        window?.isHidden = true
        window?.rootViewController = nil
        before?.makeKeyAndVisible()
        feed.detach()
        computer.stop()
        fleet.shutdown()
        for entry in feed.outbox { ChatOutbox.forget(entry) }
        feed.writing.dropFiles()
        for name in ["draft", "untold", "answers", "outbox", "editing", "plans", "forms", "pages", "home"] {
            UserDefaults.standard.removeObject(forKey: "chat-\(name)-" + chat)
        }
        UserDefaults.standard.removeObject(forKey: "questions-" + chat)
    }
}

extension UITextView {
    /// Where something is drawn in the field, from its corner, in which
    /// nothing is.
    func drawn(_ place: SourceLocation = #_sourceLocation) throws -> CGRect {
        let window = try #require(window, sourceLocation: place)
        let box = convert(bounds, to: window)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let image = UIGraphicsImageRenderer(bounds: box, format: format).image { _ in
            window.drawHierarchy(in: window.bounds, afterScreenUpdates: true)
        }
        let picture = try #require(image.cgImage, sourceLocation: place)
        let width = picture.width
        var grey = [UInt8](repeating: 0, count: width * picture.height)
        let paper = try #require(
            CGContext(
                data: &grey, width: width, height: picture.height, bitsPerComponent: 8, bytesPerRow: width,
                space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue),
            sourceLocation: place)
        paper.draw(picture, in: CGRect(x: 0, y: 0, width: width, height: picture.height))
        let ink = grey.indices.filter { abs(Int(grey[$0]) - Int(grey[0])) > 40 }
        try #require(!ink.isEmpty, "Nothing is drawn in \(box)", sourceLocation: place)
        return ink.reduce(.null) { $0.union(CGRect(x: $1 % width, y: $1 / width, width: 1, height: 1)) }
    }
}
