import MoonshipBridge
import SwiftUI
import UserNotifications

/// What an alert on this phone is of, and what can be done from it. Moonship makes one while it is awake; one that a
/// computer sent to a closed Moonship takes this shape too, once that computer was reached (`AgentAlerts.refine`).
struct AgentAlert: Codable, Equatable, Sendable {
    /// Its buttons. What answers or writes needs the phone unlocked first, by the system's own question.
    enum Act: String { case allow, refuse, reply, open }

    let token: String
    let computer: UUID
    let terminal: UInt32
    /// The conversation it was told of: another one there by then gets nothing of it.
    let chat: String?
    let kind: AlertKind
    /// As it stands on the phone, to say there what came of an answer.
    let id, title: String
    /// The question that stood over the field.
    var card: AlertCard?
    /// What is sent goes under this, once, however often it is tried.
    var key = UUID().uuidString

    private static let name = "agent-alert"
    var carried: [AnyHashable: Any] {
        ["target": token, Self.name: (try? JSONEncoder().encode(self)) ?? Data()]
    }

    init(
        token: String, computer: UUID, terminal: TerminalID, chat: String?, kind: AlertKind, id: String, title: String,
        card: AlertCard? = nil
    ) {
        (self.token, self.computer, self.terminal, self.chat) = (token, computer, terminal, chat)
        (self.kind, self.id, self.title, self.card) = (kind, id, title, card)
    }

    init?(carried: [AnyHashable: Any]) {
        guard let data = carried[Self.name] as? Data, let alert = try? JSONDecoder().decode(Self.self, from: data) else {
            return nil
        }
        self = alert
    }

    // MARK: What the system is told once

    /// The kinds of alerts, with their buttons, and with what stands there while the phone hides what they say.
    static func register(words: AlertWords = AlertWords()) {
        UNUserNotificationCenter.current().setNotificationCategories(categories(words))
    }

    static func categories(_ words: AlertWords = AlertWords()) -> Set<UNNotificationCategory> {
        let open = UNNotificationAction(identifier: Act.open.rawValue, title: String(localized: "Open"), options: .foreground)
        let reply = UNTextInputNotificationAction(
            identifier: Act.reply.rawValue, title: String(localized: "Reply"), options: .authenticationRequired,
            textInputButtonTitle: String(localized: "Send"), textInputPlaceholder: String(localized: "Message"))
        let allow = UNNotificationAction(
            identifier: Act.allow.rawValue, title: String(localized: "Allow"), options: .authenticationRequired)
        let refuse = UNNotificationAction(
            identifier: Act.refuse.rawValue, title: String(localized: "Don’t Allow"),
            options: [.authenticationRequired, .destructive])
        func category(_ name: String, _ kind: AlertKind?, _ acts: [UNNotificationAction]) -> UNNotificationCategory {
            UNNotificationCategory(
                identifier: name, actions: acts, intentIdentifiers: [], hiddenPreviewsBodyPlaceholder: words.kind(kind))
        }
        var all: Set<UNNotificationCategory> = [
            category(AlertShown.news, nil, []), category(AlertShown.locked, nil, []),
            category(Shape.card.rawValue, .asks, [allow, refuse, open]),
            category(Shape.words.rawValue, .asks, [reply, open]),
        ]
        for kind in AlertKind.allCases {
            all.insert(category(kind.rawValue, kind, kind == .done || kind == .failed ? [reply, open] : [open]))
            all.insert(category(plain(kind), kind, [open]))
        }
        return all
    }

    /// The categories of one that asks.
    enum Shape: String { case card = "asks.card", words = "asks.words" }
    static func plain(_ kind: AlertKind) -> String { kind.rawValue + ".open" }

    /// Which buttons it has. `writes`: words can be written in its conversation.
    func category(writes: Bool) -> String {
        switch kind {
        case .asks:
            guard let card else { return Self.plain(.asks) }
            return card.yes != nil ? Shape.card.rawValue : card.question != nil ? Shape.words.rawValue : Self.plain(.asks)
        case .done, .failed: return writes ? kind.rawValue : Self.plain(kind)
        default: return Self.plain(kind)
        }
    }
}

/// A question of an agent's as an alert has it: all of what is asked, or no way to answer it there.
struct AlertCard: Codable, Equatable, Sendable {
    let id: String
    /// What is asked, whole; the start of it where `yes` and `question` are not there.
    let words: String
    /// Everything it asked as it was told, by which it is known again before it is answered.
    let print: String
    /// The answers that stand on the alert.
    var yes, no: String?
    /// The question that words of one's own answer.
    var question: String?

    /// So much stands whole on an alert that is opened.
    static let letters = 240, lines = 5

    init?(_ item: ChatItem) {
        guard item.kind == "ask", item.state == "open" else { return nil }
        id = item.id
        let title = ChatVisible.text(ChatWords.local(item["title"]?.string ?? ""))
        print = Self.print(item)
        switch item["of"]?.string {
        case "allow":
            let what = item["diff"] != nil ? item["what"]?.string : item["code"]?.string ?? item["what"]?.string
            let asked = ChatVisible.text(what ?? "", breaks: item["code"] != nil)
            let whose = item["why"]?.string.map { ChatVisible.text(ChatWords.local($0)) } ?? ""
            // Why before what, as on the card.
            words = [title, whose, asked].filter { !$0.isEmpty }.joined(separator: "\n")
            guard Self.isWhole(item), Self.fits(words), !Self.destroys(what ?? "") else { return }
            let choices = item["choices"]?.array ?? []
            let yes = choices.filter { $0["no"]?.bool != true && $0["standing"]?.bool != true }
            // One plain yes and one plain no: any other set of answers is the card's own.
            guard yes.count == 1, let allows = yes[0]["id"]?.string, yes[0]["name"]?.string == "Allow",
                let refuses = choices.first(where: { $0["no"]?.bool == true })?["id"]?.string
            else { return }
            (self.yes, no) = (allows, refuses)
        case "choose":
            let questions = item["questions"]?.array ?? []
            let first = questions.first
            let names = (first?["choices"]?.array ?? []).compactMap { $0["name"]?.string }
                .map { "• " + ChatVisible.text(ChatMarkdown.line($0)) }
            let asked = first?["title"]?.string.map { ChatVisible.text(ChatMarkdown.line($0)) } ?? title
            words = ([asked] + names).filter { !$0.isEmpty }.joined(separator: "\n")
            guard questions.count == 1, first?["own"]?.bool == true, Self.fits(words) else { return }
            question = first?["id"]?.string
        default: words = title
        }
    }

    /// All that is asked is here, and it is neither a change to a file, whose lines have no room, nor a plan, nor
    /// whether a folder is trusted, nor a sign-in.
    private static func isWhole(_ item: ChatItem) -> Bool {
        item["cut"]?.bool != true && item["partial"] == nil && item["diff"] == nil && item["trust"]?.bool != true
            && item["plan"] == nil && item["code"]?.string?.isEmpty == false
    }

    static func fits(_ words: String) -> Bool {
        words.count <= letters && words.split(separator: "\n", omittingEmptySubsequences: false).count <= lines
    }

    /// Words of a command that takes something away, overwrites it, sends it out or gives more rights. Any of them, also
    /// inside of quotes: rather once too often to Moonship than once too seldom.
    private static let taking: Set<String> = [
        "rm", "rmdir", "unlink", "shred", "srm", "trash", "del", "erase", "rd", "delete", "destroy", "drop", "truncate",
        "purge", "prune", "wipe", "clean", "reset", "revert", "restore", "checkout", "switch", "stash", "rebase", "push",
        "publish", "deploy", "release", "apply", "terminate", "kill", "killall", "pkill", "shutdown", "reboot", "halt",
        "poweroff", "mkfs", "format", "fdisk", "diskutil", "dd", "mv", "move", "sudo", "su", "doas", "chmod", "chown",
        "chgrp", "eval", "exec", "ssh", "scp", "rsync", "uninstall", "remove", "launchctl", "systemctl", "crontab", "sh",
        "bash", "zsh", "fish", "remove-item", "rimraf", "flushall", "flushdb", "send",
    ]

    static func destroys(_ command: String) -> Bool {
        // Written over a file, or made by another command: neither says what it does.
        if command.contains(">") || command.contains("$(") || command.contains("`") { return true }
        if command.range(of: #"--?(force|hard|delete|remove|overwrite|yes|f)\b"#, options: .regularExpression) != nil {
            return true
        }
        let words = command.lowercased().split { !($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") }
        return words.contains { word in
            taking.contains(String(word)) || word.split(whereSeparator: { $0 == "-" || $0 == "_" }).contains { taking.contains(String($0)) }
        }
    }

    private static func print(_ item: ChatItem) -> String {
        ["of", "title", "code", "what", "where", "why", "choices", "questions", "cut", "partial"].map { name in
            item[name].map { String(describing: $0) } ?? "-"
        }.joined(separator: "\u{1f}")
    }
}

/// A conversation as an alert reaches it: over a stream of its own, which nobody sees and which leaves no trace in
/// the chat that this phone may show.
@MainActor final class AlertChat {
    let session: ChatSession

    init(_ terminal: TerminalID) {
        session = ChatSession(
            terminal: terminal, app: "iphone " + Diagnostics.version, by: UIDevice.current.name, last: 1)
    }

    /// Whether it told what stands there now, in time.
    func opens(on bridge: Bridge, within limit: Duration) async -> Bool {
        do { try session.connect(bridge) } catch { return false }
        let end = ContinuousClock.now + limit
        while !session.ready, .now < end { try? await Task.sleep(for: .milliseconds(50)) }
        return session.ready
    }

    /// The oldest card that asks now.
    var card: AlertCard? {
        session.state?.asks.lazy.compactMap { id in self.session.item(id).flatMap(AlertCard.init) }.first
    }

    func end() {
        session.giveUp(CancellationError())
        session.disconnect()
    }
}

extension Fleet {
    static func kind(_ facts: Facts, plan: PlanStop?) -> AlertKind {
        switch facts.attentionStatus {
        case "blocked": .asks
        case "error": plan != nil && facts.sleep != .notWoken ? .limit : .failed
        default: .done
        }
    }

    /// The words of an alert where its card says none.
    nonisolated static func alerted(_ kind: AlertKind, says: String, sentence: String, bundle: Bundle = .main) -> String {
        if kind == .limit || !says.isEmpty { return kind == .limit ? sentence : says }
        return switch kind {
        case .asks: String(localized: "Is waiting for you.", bundle: bundle)
        case .failed: String(localized: "Failed.", bundle: bundle)
        default: String(localized: "Finished.", bundle: bundle)
        }
    }

    /// Tells of an agent on this phone, with the question it asks where that is to be had in a moment. `mark`: it
    /// takes the place of one that its computer sent.
    func tell(of facts: Facts, on host: Computer, as mark: String? = nil) async {
        guard let token = Destination.token(profile: host.profile, id: facts.id) else { return }
        let plan = host.layout.list?.plans[facts.id], kind = Self.kind(facts, plan: plan)
        guard Preferences.shared.alertKinds.contains(kind) else { return }
        let awake = Awake()
        defer { awake.end() }
        let sentence = Self.alerted(facts, plan: plan, now: host.clock() ?? UInt64(Date.now.timeIntervalSince1970))
        let message = UNMutableNotificationContent()
        let id = mark ?? host.id.uuidString + "-" + String(facts.id)
        message.sound = mark == nil ? .default : nil
        if Preferences.shared.lock {
            (message.title, message.body) = ("Moonship", sentence)
            (message.categoryIdentifier, message.userInfo) = (AlertShown.locked, ["target": token])
        } else {
            let title = ReviewSource.visible(host.terminals[facts.id]?.called ?? facts.displayName).nilIfEmpty ?? "Moonship"
            let own = host.layout.chats[facts.id]
            var alert = AgentAlert(
                token: token, computer: host.id, terminal: facts.id, chat: own ?? host.layout.talks[facts.id], kind: kind,
                id: id, title: title)
            var writes = own != nil && kind != .asks
            if alert.chat != nil, kind == .asks || !writes, let bridge = host.bridge {
                let chat = AlertChat(facts.id)
                if await chat.opens(on: bridge, within: .milliseconds(2500)) {
                    if kind == .asks { alert.card = chat.card }
                    writes = own != nil || chat.session.state?.can.contains("queue") == true
                }
                chat.end()
            }
            // Answered meanwhile, on the computer itself: nobody is told of it any more.
            if kind == .asks, host.facts[facts.id].map({ $0.attentionStatus != "blocked" }) ?? true { return }
            message.title = title
            message.body = alert.card?.words ?? Self.alerted(kind, says: host.says(facts.id), sentence: sentence)
            message.categoryIdentifier = alert.category(writes: writes)
            message.userInfo = alert.carried
        }
        try? await UNUserNotificationCenter.current().add(.init(identifier: id, content: message, trigger: nil))
    }
}

/// What was pressed on an alert, done while Moonship stays where it is: it reaches the computer, looks that the same
/// question still stands there, answers it once, and says on the alert what came of it.
@MainActor final class AlertActs {
    static let shared = AlertActs()

    enum Outcome: Equatable { case allowed, refused, sent, answered, unsent }

    static func says(_ outcome: Outcome, bundle: Bundle = .main) -> String {
        switch outcome {
        case .allowed: String(localized: "Allowed.", bundle: bundle)
        case .refused: String(localized: "Not allowed.", bundle: bundle)
        case .sent: String(localized: "Sent.", bundle: bundle)
        case .answered: String(localized: "It was answered already.", bundle: bundle)
        case .unsent: String(localized: "It was not sent. Open Moonship to see why.", bundle: bundle)
        }
    }

    func act(_ act: AgentAlert.Act, words: String?, on alert: AgentAlert) async {
        let awake = Awake()
        defer { awake.end() }
        let outcome = await reach(alert.computer, alert.terminal, token: alert.token) { chat in
            await Self.answer(act, words: words, alert, in: chat)
        }
        if outcome != .sent, act == .reply, let words, let chat = alert.chat { keep(words, chat, alert.key, went: outcome == nil) }
        await tell(outcome ?? .unsent, alert.title, id: alert.id, carried: ["target": alert.token])
    }

    /// Words for one that its computer sent: whether its conversation takes them is known only there.
    func reply(_ words: String, to target: AlertTarget) async {
        let awake = Awake()
        defer { awake.end() }
        let profiles = (try? Vault.read([Profile].self, "profiles")) ?? []
        guard let terminal = target.terminal,
            let profile = profiles.first(where: { $0.id == target.computer && $0.keeper == target.keeper }),
            let token = Destination.token(profile: profile, id: terminal)
        else { return await tell(.unsent, "Moonship", id: target.computer.uuidString, carried: [:]) }
        var (heard, key) = (nil as String?, UUID().uuidString)
        if let number = target.number { key = "alert-\(target.computer.uuidString)-\(number)" }
        let outcome = await reach(target.computer, terminal, token: token) { chat in
            heard = chat.session.hello?.chat
            guard chat.session.state?.can.contains("queue") == true || chat.session.state?["follows"]?.bool != true else { return .unsent }
            return await Self.send(words, key: key, in: chat)
        }
        if outcome != .sent {
            if let chat = heard {
                keep(words, chat, key, went: outcome == nil)
            } else {
                Self.left.append(words)
            }
        }
        await tell(outcome ?? .unsent, "Moonship", id: "reply-" + token, carried: ["target": token])
    }

    /// Words of a reply whose conversation could not be told: they stand in New Work as Moonship opens next.
    static var left: [String] {
        get { UserDefaults.standard.stringArray(forKey: "alert-words") ?? [] }
        set { UserDefaults.standard.set(newValue.isEmpty ? nil : newValue, forKey: "alert-words") }
    }

    /// nil: there was no answer, and it may have arrived.
    private static func answer(_ act: AgentAlert.Act, words: String?, _ alert: AgentAlert, in chat: AlertChat) async -> Outcome? {
        let session = chat.session
        // Another conversation stands there now: what was shown was not its question.
        if session.state?["follows"]?.bool == true {
            session.meant = alert.chat
        } else if let known = alert.chat, let now = session.hello?.chat, known != now {
            return act == .reply ? .unsent : .answered
        }
        guard let card = alert.card else {
            return act == .reply ? await send(words ?? "", key: alert.key, in: chat) : .unsent
        }
        guard let now = session.item(card.id).flatMap(AlertCard.init), now.print == card.print,
            session.state?.asks.contains(card.id) == true
        else { return .answered }
        var line: [String: Any] = ["do": "answer", "ask": card.id]
        switch act {
        case .allow:
            guard let yes = now.yes, yes == card.yes else { return .unsent }
            line["choice"] = yes
        case .refuse:
            guard let no = now.no, no == card.no else { return .unsent }
            line["choice"] = no
        case .reply:
            guard let question = now.question, let words = ChatAsk.words(words) else { return .unsent }
            line["answers"] = [question: [words]]
        case .open: return .unsent
        }
        do {
            try await session.request(session.seen(line), key: alert.key)
            return act == .allow ? .allowed : act == .refuse ? .refused : .sent
        } catch ChatFailure.refused {
            return session.item(card.id)?.state == "open" ? .unsent : .answered
        } catch { return nil }
    }

    private static func send(_ words: String, key: String, in chat: AlertChat) async -> Outcome? {
        guard let words = ChatAsk.words(words) else { return .unsent }
        let after = chat.session.state?.asks.isEmpty == false
        do {
            let line: [String: Any] = ["do": "send", "text": words, "files": [String](), "when": after ? "after" : "now"]
            try await chat.session.request(chat.session.seen(line), key: key)
            return .sent
        } catch ChatFailure.refused {
            return .unsent
        } catch { return nil }
    }

    /// The conversation over a connection that is there, else over one made for this alone. nil: it was not reached,
    /// or fell silent.
    private func reach(
        _ computer: UUID, _ terminal: TerminalID, token: String, _ work: @escaping @MainActor (AlertChat) async -> Outcome?
    ) async -> Outcome? {
        func there(_ fleet: Fleet) -> Bridge? {
            guard let host = fleet.computers.first(where: { $0.id == computer }), host.online,
                Destination.token(profile: host.profile, id: terminal) == token, host.facts[terminal] != nil
            else { return nil }
            return host.bridge
        }
        for fleet in ProfileWindows.shared.all {
            guard let bridge = there(fleet) else { continue }
            let chat = AlertChat(terminal)
            // One that slept may only seem to be there.
            if await chat.opens(on: bridge, within: .seconds(4)) { return await ends(chat, work) }
            chat.end()
        }
        guard let profile = (try? Vault.read([Profile].self, "profiles"))?.first(where: { $0.id == computer }),
            let target = WorkspaceTarget(profile, terminal), target.token == token
        else { return .unsent }
        let fleet = Fleet(target: target)
        // The phone was unlocked for this, by its own question.
        fleet.locked = false
        fleet.start()
        defer { fleet.shutdown() }
        let end = ContinuousClock.now + .seconds(18)
        while ContinuousClock.now < end {
            if let bridge = there(fleet) {
                let chat = AlertChat(terminal)
                if await chat.opens(on: bridge, within: .seconds(5)) { return await ends(chat, work) }
                chat.end()
            }
            try? await Task.sleep(for: .milliseconds(200))
        }
        return .unsent
    }

    private func ends(_ chat: AlertChat, _ work: @escaping @MainActor (AlertChat) async -> Outcome?) async -> Outcome? {
        let late = Task {
            try await Task.sleep(for: .seconds(8))
            chat.end()
        }
        defer {
            late.cancel()
            chat.end()
        }
        return await work(chat)
    }

    /// Words that did not go stand in the field of their conversation. Where they may have arrived they wait with the
    /// key they went under, and are taken once.
    private func keep(_ words: String, _ chat: String, _ key: String, went: Bool) {
        guard let words = ChatAsk.words(words) else { return }
        let writing = ChatWriting.of(chat)
        if went {
            guard !writing.outbox.contains(where: { $0.key == key }) else { return }
            writing.outbox.append(.init(key: key, text: words, when: "after"))
        } else {
            writing.text = ChatWriting.joined([writing.text, words])
        }
    }

    private func tell(_ outcome: Outcome, _ title: String, id: String, carried: [AnyHashable: Any]) async {
        let message = UNMutableNotificationContent()
        (message.title, message.body) = (title, Self.says(outcome))
        message.categoryIdentifier = AgentAlert.plain(.done)
        message.userInfo = carried
        message.interruptionLevel = outcome == .unsent ? .active : .passive
        try? await UNUserNotificationCenter.current().add(.init(identifier: id, content: message, trigger: nil))
    }
}
