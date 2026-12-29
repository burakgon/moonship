import MoonshipBridge
import SwiftUI

/// What an agent may do unasked, as its chat names its modes (0.29): Ask
/// Before Edits, Accept Edits, Auto, Full Access, those the agent has, each
/// with what it means for that agent; and Plan First, a switch. A chat of
/// before names none, and its modes show as they are.
struct ChatAccess: Equatable {
    struct Choice: Equatable, Identifiable {
        let id: String
        /// ask, edits, auto or full.
        let kind: String
        let name: String
        let about: String
        /// Why it cannot be chosen now.
        var why: String? = nil
    }

    static let words: [(kind: String, name: String)] = [
        ("ask", String(localized: "Ask Before Edits")), ("edits", String(localized: "Accept Edits")),
        ("auto", String(localized: "Auto")), ("full", String(localized: "Full Access")),
    ]

    let choices: [Choice]
    /// The kind in force; while it plans, the one it goes back to.
    let current: String?
    /// The plan's choice: its id, whether it holds, what turning it off
    /// chooses, and why it cannot be chosen now.
    let plan: (id: String, on: Bool, back: String, why: String?)?
    /// None of them can be chosen now, and why, where the chat says it.
    let locked: Bool
    let why: String?
    /// What the chats of its account begin with (0.54): the kind, empty where the agent decides, and how the
    /// account is called. A computer of before does not say it.
    let begins: Begins?

    struct Begins: Equatable {
        let kind: String
        let of: String
    }

    static func == (a: ChatAccess, b: ChatAccess) -> Bool {
        a.choices == b.choices && a.current == b.current && a.locked == b.locked && a.why == b.why && a.begins == b.begins
            && a.plan?.id == b.plan?.id && a.plan?.on == b.plan?.on && a.plan?.back == b.plan?.back
            && a.plan?.why == b.plan?.why
    }

    init?(_ state: ChatState?) {
        guard let mode = ChatStart.option(state, "mode") else { return nil }
        let all = mode["choices"]?.array ?? []
        var choices = all.compactMap { choice -> Choice? in
            guard let id = choice["id"]?.string, let kind = choice["access"]?.string,
                let name = Self.words.first(where: { $0.kind == kind })?.name
            else { return nil }
            return Choice(
                id: id, kind: kind, name: name, about: choice["about"]?.string ?? "", why: ChatStart.why(choice))
        }
        choices.sort { a, b in
            (Self.words.firstIndex { $0.kind == a.kind } ?? 0) < (Self.words.firstIndex { $0.kind == b.kind } ?? 0)
        }
        let planChoice = all.first { $0["plan"]?.bool == true }
        guard !choices.isEmpty || planChoice != nil else { return nil }
        let value = mode["value"]?.string ?? ""
        let planning = planChoice?["id"]?.string == value
        let first = choices.first?.id ?? ""
        let held = planning ? (mode["before"]?.string.flatMap { $0.isEmpty ? nil : $0 } ?? first) : value
        self.choices = choices
        current = choices.first { $0.id == held }?.kind
        if let id = planChoice?["id"]?.string {
            plan = (
                id, planning, held.isEmpty || held == value ? (choices.first?.id ?? "default") : held,
                ChatStart.why(planChoice)
            )
        } else {
            plan = nil
        }
        locked = ChatStart.locked(mode)
        why = ChatStart.why(mode)
        begins = mode["begins"].flatMap { told in
            guard let kind = told["access"]?.string, let of = told["of"]?.string, !of.isEmpty else { return nil }
            return Begins(kind: kind, of: of)
        }
    }

    /// The one in force as what the chats of its account could begin with, and whether they do.
    var beginning: (kind: String, of: String, holds: Bool)? {
        guard let begins, let current else { return nil }
        return (current, begins.of, begins.kind == current)
    }

    /// What a person reads of a kind.
    static func named(_ kind: String) -> String { words.first { $0.kind == kind }?.name ?? kind }

    /// As the choices of a menu, Plan First among them after those that ask.
    var items: [MenuChoice] {
        func named(_ kinds: [String]) -> [MenuChoice] {
            choices.filter { kinds.contains($0.kind) }.map { MenuChoice(id: $0.id, title: $0.name, why: $0.why) }
        }
        let first = plan.map { [MenuChoice(id: $0.id, title: String(localized: "Plan First"), why: $0.why)] } ?? []
        return named(["ask", "edits"]) + first + named(["auto", "full"])
    }

    /// What it may do unasked in one word, beside the agent's mark at the
    /// field, as something said of it: "Asks", "Edits", "Auto", "Full".
    static func word(_ kind: String) -> String {
        switch kind {
        case "ask": String(localized: "Asks", comment: "What an agent does before it edits, in one word")
        case "edits": String(localized: "Edits", comment: "What an agent does without asking, in one word")
        case "auto": String(localized: "Auto", comment: "A chat's mode in one word")
        default: String(localized: "Full", comment: "A chat's mode in one word: Full Access")
        }
    }

    /// The sign of a kind, or of a plan first.
    static func sign(_ kind: String?) -> String {
        switch kind {
        case "edits": "pencil"
        case "auto": "bolt"
        case "full": "lock.open"
        case "plan": "checklist"
        default: "hand.raised"
        }
    }

    /// The mode in force by its whole name, "Plan First" while it plans.
    var name: String? {
        plan?.on == true ? String(localized: "Plan First") : choices.first { $0.kind == current }?.name
    }

    /// The colour of how much it may do unasked.
    static func ink(_ kind: String?) -> Color {
        switch kind {
        case "full": Ink.failed
        case "auto", "edits": Ink.waitingText
        default: Ink.done
        }
    }
}

/// What the agent may do, as a sheet: each choice with the line that says
/// what it lets the agent do, before it is chosen (a menu's item on a phone
/// shows no such line), and Plan First as a switch with its own.
struct ChatAccessSheet: View {
    let feed: ChatFeed
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @State private var askingFull: ChatAccess.Choice?

    static func warning(_ choice: ChatAccess.Choice) -> String {
        choice.about.isEmpty
            ? String(localized: "It runs commands and changes files without asking first.")
            : ChatWords.local(choice.about)
    }

    var body: some View {
        NavigationStack {
            List {
                if let access = ChatAccess(feed.state) {
                    Section {
                        ForEach(access.choices) { choice in
                            Button {
                                if choice.kind == "full" && choice.kind != access.current && !feed.fullAccessAsked {
                                    askingFull = choice
                                } else {
                                    feed.ask(["do": "option", "id": "mode", "value": choice.id])
                                    dismiss()
                                }
                            } label: {
                                ChatChoiceRow(
                                    name: choice.name, about: ChatWords.local(choice.about), why: choice.why,
                                    ink: ChatAccess.ink(choice.kind), chosen: choice.kind == access.current,
                                    shut: access.locked || choice.why != nil)
                            }
                            .buttonStyle(ChoicePress()).disabled(access.locked || choice.why != nil)
                            .accessibilityIdentifier("chat-access-" + choice.kind)
                        }
                    } header: {
                        VStack(alignment: .leading, spacing: 4) {
                            CardTitle("What \(feed.agentName) may do unasked")
                            if let why = access.why {
                                Text(verbatim: why).font(.subheadline).foregroundStyle(Ink.waitingText).textCase(nil)
                                    .accessibilityIdentifier("chat-access-why")
                            }
                        }
                    }
                    if let plan = access.plan {
                        Section {
                            Toggle(
                                isOn: Binding(
                                    get: { plan.on },
                                    set: { feed.ask(["do": "option", "id": "mode", "value": $0 ? plan.id : plan.back]) })
                            ) {
                                VStack(alignment: .leading, spacing: 2) {
                                    let shut = access.locked || plan.why != nil
                                    Text("Plan First").foregroundStyle(shut ? Ink.secondary : Color.primary)
                                    Text("It plans and changes nothing until you agree.")
                                        .font(.footnote).foregroundStyle(Ink.secondary)
                                    if let why = plan.why {
                                        Text(verbatim: why).font(.footnote).foregroundStyle(Ink.waitingText)
                                    }
                                }
                            }
                            .toggleStyle(GreenSwitch())
                            .disabled(access.locked || plan.why != nil)
                            .accessibilityIdentifier("chat-access-plan")
                        }
                    }
                    if let begins = access.beginning {
                        Section {
                            Button {
                                feed.ask(["do": "begins", "access": begins.kind])
                            } label: {
                                ChatChoiceRow(
                                    name: String(localized: "Default for \(begins.of)"),
                                    about: String(
                                        localized:
                                            "New chats and Terminals of \(begins.of) begin with “\(ChatAccess.named(begins.kind))”."),
                                    ink: nil, chosen: begins.holds)
                            }
                            .buttonStyle(ChoicePress()).disabled(begins.holds)
                            .accessibilityIdentifier("chat-access-begins")
                        }
                    }
                }
            }
            .sheetTitle("What It May Do")
        }
        .fittedSheet()
        .sheetGround(theme.raisedSheet)
        .alert(
            Text("Give \(feed.agentName) Full Access?"),
            isPresented: Binding(get: { askingFull != nil }, set: { if !$0 { askingFull = nil } }),
            presenting: askingFull
        ) { choice in
            Button("Give Full Access", role: .destructive) {
                feed.fullAccessAsked = true
                feed.ask(["do": "option", "id": "mode", "value": choice.id])
                dismiss()
            }
            Button("Cancel", role: .cancel) {}
        } message: { choice in
            Text(verbatim: Self.warning(choice))
        }
    }
}

/// How much a chat shows, for every chat on the phone, each way with its line.
struct ChatShowsSheet: View {
    let feed: ChatFeed
    @AppStorage(ChatHides.key) private var hides = ""
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme

    var body: some View {
        NavigationStack {
            List {
                Section {
                    ForEach(ChatShows.allCases) { choice in
                        Button {
                            ChatShows.choose(choice)
                            dismiss()
                        } label: {
                            ChatChoiceRow(
                                name: String(localized: choice.title), about: String(localized: choice.about), ink: nil,
                                chosen: choice == feed.shows)
                        }
                        .buttonStyle(.plain)
                        .accessibilityIdentifier("chat-shows-" + choice.rawValue)
                    }
                } footer: {
                    Text("For every chat on this phone.").foregroundStyle(Ink.secondary)
                }
                if !ChatHides(parse: hides).all.isEmpty { Section { ChatHiddenRows() } }
                Section { ChatLooksRows() }
                Section {
                    ChatOpensSwitch()
                } footer: {
                    Text("Your last message is at the top then, and what answers it under it.")
                        .foregroundStyle(Ink.secondary)
                }
                Section { ChatTicksSwitch() }
                Section {
                    ChatReturn()
                } footer: {
                    Text("On a keyboard with keys. ⌘Return sends then.").foregroundStyle(Ink.secondary)
                }
            }
            .sheetTitle("Chats Show")
        }
        .fittedSheet()
        .sheetGround(theme.raisedSheet)
    }
}

/// A row that is pressed, and leaves its look to the row where it cannot be:
/// the system would dim the words that say why.
private struct ChoicePress: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.opacity(configuration.isPressed ? 0.5 : 1)
    }
}

/// A choice with its line under it, and a check where it is the one chosen.
/// One that cannot be chosen now is dim and says why; its words can be read.
struct ChatChoiceRow: View {
    let name: String
    let about: String
    var why: String? = nil
    let ink: Color?
    let chosen: Bool
    var shut = false

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            if let ink { Circle().fill(ink).frame(width: 8, height: 8).opacity(shut ? 0.45 : 1) }
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: name).font(.body.weight(chosen ? .semibold : .regular))
                    .foregroundStyle(shut ? Ink.secondary : Color.primary)
                if !about.isEmpty {
                    Text(verbatim: about).font(.footnote).foregroundStyle(Ink.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if let why {
                    Text(verbatim: why).font(.footnote).foregroundStyle(Ink.waitingText)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 8)
            if chosen { Image(systemName: "checkmark").font(.body.weight(.semibold)).foregroundStyle(Brand.blue) }
        }
        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading).contentShape(.rect)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }
}

/// One of the agent's own commands, or a skill it was given, as the chat's program tells it.
struct ChatCommand: Equatable, Sendable {
    let name: String
    /// What it does, in the phone's language where the engine's table says it; in few words where it has such.
    let about: String
    let hint: String
    /// It was given to the agent by a file, its person's or a plugin's: it can be told of it anywhere in a
    /// message by its name. A program before 0.52 does not say so.
    let isGiven: Bool
    /// Where that file is, for one whose words can be put into a message.
    let path: String?
    fileprivate let near: ChatSlash.Near

    init(
        _ name: String, _ about: String = "", short: String = "", hint: String = "", from: String = "", path: String? = nil
    ) {
        self.path = path.flatMap { $0.hasPrefix("/") ? $0 : nil }
        self.name = name.hasPrefix("/") ? name : "/" + name
        self.about = short.isEmpty ? about : short
        self.hint = hint
        isGiven = from == "project" || from == "you" || from.hasPrefix("plugin")
        near = ChatSlash.Near(self.name, short.isEmpty || short == about ? [about] : [short, about])
    }

    init?(_ told: ChatValue) {
        guard let name = told["name"]?.string else { return nil }
        func words(_ key: String) -> String { told[key]?.string ?? "" }
        self.init(
            name, ChatWords.local(words("about")), short: ChatWords.local(words("short")), hint: words("hint"),
            from: words("from"), path: told["path"]?.string)
    }
}

/// A command of the `/` list: the chat's own, which the phone does, or the
/// agent's, which goes into the field.
struct ChatSlash: Identifiable, Equatable {
    /// Its name and what it says of itself, as they are compared with what is typed.
    struct Near: Equatable, Sendable {
        let name: NearWords
        let about: [NearWords]

        init(_ name: String, _ about: [String]) {
            self.name = NearWords(String(name.drop { $0 == "/" }))
            self.about = about.filter { !$0.isEmpty }.map(NearWords.init)
        }
    }

    enum Run: Equatable {
        /// Words into the field; sent as the agent's own command.
        case words
        case panel(ChatPanel)
        case clear, compact, plan, model, fork, side, changes
        /// Shown dimmed (0.31): a panel the phone has not got yet.
        case computerOnly

        /// It is done to the conversation as that stands there (`ChatFeed.acts`).
        var acts: Bool { [.clear, .compact, .plan].contains(self) }
    }

    let name: String
    let about: String
    let hint: String
    let run: Run
    private let near: Near
    var id: String { name }

    init(name: String, about: String, hint: String, run: Run) {
        (self.name, self.about, self.hint, self.run) = (name, about, hint, run)
        near = Near(name, [about])
    }

    init(_ command: ChatCommand) {
        (name, about, hint, run, near) = (command.name, command.about, command.hint, .words, command.near)
    }

    /// Commands that open a panel the phones have not got in this round:
    /// left out rather than opening nothing.
    static let notHere: Set<String> = ["/memory", "/permissions", "/review", "/drafts"]

    /// Moonship's own commands for this chat, those it can do now.
    @MainActor static func own(_ feed: ChatFeed) -> [ChatSlash] {
        let can = feed.state?.can ?? []
        let agent = feed.hello?.agent ?? ""
        var list = [ChatSlash]()
        func add(_ name: String, _ about: String, _ run: Run, _ offered: Bool) {
            if offered { list.append(ChatSlash(name: name, about: about, hint: "", run: run)) }
        }
        add("/status", String(localized: "Version, account, model, folder and what is left"), .panel(.status), can.contains("status"))
        // One with a command of that name that fills more than the total
        // says keeps its own.
        add(
            "/context", String(localized: "How full the conversation is, and what fills it where the agent says"),
            .panel(.context),
            feed.tellsKinds || feed.tellsContext && !feed.commands.contains { $0.name == "/context" })
        add(
            "/agents", String(localized: "Sub-agents: the ones at work, and the types it may start"),
            .panel(.agents), can.contains("agents"))
        add("/mcp", String(localized: "MCP servers, their tools, and turning one off"), .panel(.mcp), feed.tellsServers)
        add("/todos", String(localized: "The to-do list of this conversation"), .panel(.todos), ["claude", "codex"].contains(agent))
        add("/cost", String(localized: "What this conversation used, with its status"), .panel(.context), can.contains("status"))
        add("/usage", String(localized: "How much of the plan is left, with its status"), .panel(.status), can.contains("status"))
        add("/clear", String(localized: "Begin a new conversation in this chat"), .clear, can.contains("clear"))
        add("/compact", String(localized: "Compact the conversation to free its room"), .compact, can.contains("compact"))
        add("/plan", String(localized: "Plan first, and change nothing until you agree"), .plan, ChatAccess(feed.state)?.plan != nil)
        add("/model", String(localized: "Choose the model and effort"), .model, ChatStart.option(feed.state, "model") != nil)
        add("/fork", String(localized: "A new chat that goes on from the last answer"), .fork, can.contains("fork"))
        let asks = String(localized: "Ask beside the conversation: nothing of it stays here")
        for name in ["/btw", "/side"] { add(name, asks, .side, can.contains("fork") && !feed.isSide) }
        add("/diff", String(localized: "The changes in this workspace"), .changes, true)
        return list
    }

    /// Every command: the chat's own, then the agent's, then what the agent was
    /// given by files; the agent's of the same name is listed once, as Moonship's.
    @MainActor static func all(_ feed: ChatFeed, agents: [ChatCommand]) -> [ChatSlash] {
        let own = own(feed)
        let names = Set(own.map(\.name))
        let theirs = agents.filter { !names.contains($0.name) && !notHere.contains($0.name) }
        // Those of the computer alone stay in the list, dimmed, and say so.
        let away = agents.filter { !names.contains($0.name) && notHere.contains($0.name) }.map {
            ChatSlash(name: $0.name, about: String(localized: "On your computer"), hint: "", run: .computerOnly)
        }
        return own + (theirs.filter { !$0.isGiven } + theirs.filter(\.isGiven)).map(ChatSlash.init) + away
    }

    /// What a "/" within a message offers: what the agent was given by files,
    /// written there by its name, and the two of the chat's own that are done
    /// at once and leave the message as it is.
    @MainActor static func within(_ feed: ChatFeed) -> [ChatSlash] {
        feed.commands.filter { $0.isGiven && !notHere.contains($0.name) }.map(ChatSlash.init)
            + own(feed).filter { $0.run == .model || $0.run == .plan }
    }

    /// What a ":" offers: what the agent was given by files, by its name.
    @MainActor static func skills(_ feed: ChatFeed) -> [ChatSlash] {
        feed.commands.compactMap { one in
            skill(one).map { ChatSlash(name: $0, about: one.about, hint: "", run: .words) }
        }
    }

    /// The name one goes by behind a ":"; nil for one whose words nobody can read.
    static func skill(_ command: ChatCommand) -> String? {
        guard command.isGiven, command.path != nil, !notHere.contains(command.name) else { return nil }
        return ":" + command.name.drop { $0 == "/" || $0 == "$" }
    }

    /// What the words of a field may name in this chat: nothing in a line to run.
    @MainActor static func known(_ feed: ChatFeed, on host: Computer) -> FieldNames {
        guard !feed.isLine else { return FieldNames() }
        let commands = feed.commands.map { ($0.name, $0.isGiven) } + own(feed).map { ($0.name, false) }
        return FieldNames(
            files: feed.paths, folder: feed.hello?.folder ?? "",
            places: Set(ConversationPlaces(host).projects.map(\.root)), commands: Dictionary(commands) { $0 || $1 })
    }

    /// Those of a list that have what was typed after the "/", the nearest first
    /// and of those as near the ones that stand first; all of them where nothing
    /// was. Where `about` it is looked for in what they do too, and as letters
    /// that only stand in order: both from three letters on.
    static func filter(_ list: [ChatSlash], _ typed: String, about: Bool = true) -> [ChatSlash] {
        guard !typed.isEmpty else { return list }
        let typed = NearWords(typed)
        let isLong = about && typed.count > 2
        var counts = Nearest.name
        if !about { counts.inside = nil }
        if !isLong { counts.inOrder = nil }
        let found = list.enumerated().compactMap { place, slash -> (score: Int, place: Int, slash: ChatSlash)? in
            let of = [Nearest.score(slash.near.name, typed, counts)]
                + (isLong ? slash.near.about.map { Nearest.score($0, typed, Nearest.about) } : [])
            return of.compactMap(\.self).min().map { ($0, place, slash) }
        }
        return found.sorted { ($0.score, $0.place) < ($1.score, $1.place) }.map(\.slash)
    }

    /// One of Moonship's own typed whole in the field and sent: what it does
    /// instead of going to the agent as words.
    @MainActor static func typed(_ text: String, feed: ChatFeed) -> (ChatSlash, String)? {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.hasPrefix("/") else { return nil }
        let word = String(trimmed.prefix { !$0.isWhitespace })
        guard let command = own(feed).first(where: { $0.name == word }) else { return nil }
        return (command, trimmed.dropFirst(word.count).trimmingCharacters(in: .whitespacesAndNewlines))
    }

    /// One of the panels typed to an agent that has none of it and no command
    /// of its own by that name: why it is no message to it.
    @MainActor static func none(_ text: String, feed: ChatFeed) -> String? {
        guard feed.commandsRead, !names(text, feed: feed) else { return nil }
        switch text {
        case "/context": return String(localized: "\(feed.agentName) cannot show Context in this chat.")
        case "/agents": return String(localized: "\(feed.agentName) cannot show Sub-agents in this chat.")
        default: return nil
        }
    }

    /// Whether it is a command: one of Moonship's own, which is done at once,
    /// or one the agent has by that name, which is a turn of its own. Until
    /// the agent's own are known, whatever begins as one is.
    @MainActor static func names(_ text: String, feed: ChatFeed) -> Bool {
        let word = text.split(maxSplits: 1, whereSeparator: \.isWhitespace).first ?? ""
        guard word.hasPrefix("/") else { return false }
        return !feed.commandsRead || typed(text, feed: feed) != nil || feed.commands.contains { $0.name == word }
    }
}

extension ChatFeed {
    /// Asks for the commands the agent has, once for a conversation. An
    /// answer that comes once another is here is not that one's.
    func readCommands() async {
        guard commands.isEmpty, let hello else { return }
        let answer = try? await session.request(["do": "commands"])
        guard self.hello?.chat == hello.chat else { return }
        commandsRead = answer != nil
        commands = (answer?["commands"]?.array ?? []).prefix(400).compactMap(ChatCommand.init)
    }
}
