import MoonshipBridge
import SwiftUI

/// What an agent may do unasked, as its chat names its modes (0.29): Ask
/// First, Accept Edits, Auto, Full Access, those the agent has, each with
/// what it means for that agent; and Plan First, a switch. A chat of before
/// names none, and its modes show as they are.
struct ChatAccess: Equatable {
    struct Choice: Equatable, Identifiable {
        let id: String
        /// ask, edits, auto or full.
        let kind: String
        let name: String
        let about: String
    }

    static let words: [(kind: String, name: String)] = [
        ("ask", String(localized: "Ask First")), ("edits", String(localized: "Accept Edits")),
        ("auto", String(localized: "Auto")), ("full", String(localized: "Full Access")),
    ]

    let choices: [Choice]
    /// The kind in force; while it plans, the one it goes back to.
    let current: String?
    /// The plan's choice: its id, whether it holds, and what turning it off
    /// chooses.
    let plan: (id: String, on: Bool, back: String)?
    let locked: Bool

    static func == (a: ChatAccess, b: ChatAccess) -> Bool {
        a.choices == b.choices && a.current == b.current && a.locked == b.locked && a.plan?.id == b.plan?.id
            && a.plan?.on == b.plan?.on && a.plan?.back == b.plan?.back
    }

    init?(_ state: ChatState?) {
        guard let mode = ChatStart.option(state, "mode") else { return nil }
        let all = mode["choices"]?.array ?? []
        var choices = all.compactMap { choice -> Choice? in
            guard let id = choice["id"]?.string, let kind = choice["access"]?.string,
                let name = Self.words.first(where: { $0.kind == kind })?.name
            else { return nil }
            return Choice(id: id, kind: kind, name: name, about: choice["about"]?.string ?? "")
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
            plan = (id, planning, held.isEmpty || held == value ? (choices.first?.id ?? "default") : held)
        } else {
            plan = nil
        }
        locked = mode["locked"]?.bool == true
    }

    var shown: String { Self.words.first { $0.kind == current }?.name ?? "" }

    /// The colour of how much it may do unasked.
    static func ink(_ kind: String?) -> Color {
        switch kind {
        case "full": Ink.failed
        case "auto", "edits": Ink.waitingText
        default: Ink.done
        }
    }
}

/// The choices of what the agent may do, for a menu: each with what it
/// means for this agent, and Plan First as a switch. Full Access goes
/// through `full` once.
struct ChatAccessItems: View {
    let feed: ChatFeed
    let access: ChatAccess
    let full: (ChatAccess.Choice) -> Void

    static func warning(_ choice: ChatAccess.Choice) -> String {
        choice.about.isEmpty
            ? String(localized: "It runs commands and changes files without asking first.")
            : ChatWords.local(choice.about)
    }

    var body: some View {
        Section {
            ForEach(access.choices) { choice in
                Button {
                    if choice.kind == "full" && choice.kind != access.current && !feed.fullAccessAsked {
                        full(choice)
                    } else {
                        feed.ask(["do": "option", "id": "mode", "value": choice.id])
                    }
                } label: {
                    Label {
                        Text(verbatim: choice.name)
                        if !choice.about.isEmpty { Text(verbatim: ChatWords.local(choice.about)) }
                    } icon: {
                        if choice.kind == access.current { Image(systemName: "checkmark") }
                    }
                }
                .disabled(access.locked)
                .accessibilityIdentifier("chat-access-" + choice.kind)
            }
        } header: {
            Text("What \(feed.agentName) may do unasked")
        }
        if let plan = access.plan {
            Section {
                Button {
                    feed.ask(["do": "option", "id": "mode", "value": plan.on ? plan.back : plan.id])
                } label: {
                    Label {
                        Text("Plan First")
                        Text("It plans and changes nothing until you agree.")
                    } icon: {
                        if plan.on { Image(systemName: "checkmark") }
                    }
                }
                .disabled(access.locked)
                .accessibilityIdentifier("chat-access-plan")
            }
        }
    }
}

/// The control's face: a dot in the colour of how much it may do, its word,
/// and "Plan" while it plans first.
struct ChatAccessLabel: View {
    let access: ChatAccess

    var body: some View {
        HStack(spacing: 6) {
            Circle().fill(ChatAccess.ink(access.current)).frame(width: 8, height: 8)
            if !access.shown.isEmpty {
                Text(verbatim: access.shown).chatFont(size: 14.5).foregroundStyle(Ink.secondary).lineLimit(1)
            }
            if access.plan?.on == true {
                Text("Plan").chatFont(size: 13.5, weight: .semibold).foregroundStyle(Ink.working).fixedSize()
            }
        }
        .frame(minHeight: 36).contentShape(.rect)
    }
}

/// A command of the `/` list: the chat's own, which the phone does, or the
/// agent's, which goes into the field.
struct ChatSlash: Identifiable, Equatable {
    enum Run: Equatable {
        /// Words into the field; sent as the agent's own command.
        case words
        case panel(ChatPanel)
        case clear, compact, plan, model, fork, changes
    }

    let name: String
    let about: String
    let hint: String
    let run: Run
    var id: String { name }

    /// Commands that open a panel the phones have not got in this round:
    /// left out rather than opening nothing.
    static let notHere: Set<String> = ["/memory", "/permissions", "/agents", "/review", "/drafts", "/btw", "/side"]

    /// Moonship's own commands for this chat, those it can do now.
    @MainActor static func own(_ feed: ChatFeed) -> [ChatSlash] {
        let can = feed.state?.can ?? []
        let agent = feed.hello?.agent ?? ""
        var list = [ChatSlash]()
        func add(_ name: String, _ about: String, _ run: Run, _ offered: Bool) {
            if offered { list.append(ChatSlash(name: name, about: about, hint: "", run: run)) }
        }
        add("/status", String(localized: "Version, account, model, folder and what is left"), .panel(.status), can.contains("status"))
        add("/context", String(localized: "What fills the conversation's room, by kind"), .panel(.context), can.contains("context"))
        add("/mcp", String(localized: "MCP servers, their tools, and turning one off"), .panel(.mcp), can.contains("mcp"))
        add("/todos", String(localized: "The to-do list of this conversation"), .panel(.todos), ["claude", "codex"].contains(agent))
        add("/cost", String(localized: "What this conversation used, with its status"), .panel(.status), can.contains("status"))
        add("/usage", String(localized: "How much of the plan is left, with its status"), .panel(.status), can.contains("status"))
        add("/clear", String(localized: "Begin a new conversation in this chat"), .clear, can.contains("clear"))
        add("/compact", String(localized: "Compact the conversation to free its room"), .compact, can.contains("compact"))
        add("/plan", String(localized: "Plan first, and change nothing until you agree"), .plan, ChatAccess(feed.state)?.plan != nil)
        add("/model", String(localized: "Choose the model and effort"), .model, ChatStart.option(feed.state, "model") != nil)
        add("/fork", String(localized: "A new chat that goes on from the last answer"), .fork, can.contains("fork"))
        add("/diff", String(localized: "The changes in this workspace"), .changes, true)
        return list
    }

    /// Every command, the chat's own first; the agent's of the same name is
    /// listed once, as Moonship's.
    @MainActor static func all(_ feed: ChatFeed, agents: [(name: String, about: String, hint: String)]) -> [ChatSlash] {
        let own = own(feed)
        let names = Set(own.map(\.name))
        let theirs = agents.filter { !names.contains($0.name) && !notHere.contains($0.name) }.map {
            ChatSlash(name: $0.name, about: $0.about, hint: $0.hint, run: .words)
        }
        return own + theirs
    }

    /// Those whose name or line holds what is typed after `/`.
    static func filter(_ list: [ChatSlash], _ query: String) -> [ChatSlash] {
        guard !query.isEmpty else { return list }
        let query = query.lowercased()
        let starts = list.filter { $0.name.dropFirst().lowercased().hasPrefix(query) }
        let rest = list.filter {
            !$0.name.dropFirst().lowercased().hasPrefix(query)
                && ($0.name.lowercased().contains(query) || $0.about.lowercased().contains(query))
        }
        return starts + rest
    }

    /// One of Moonship's own typed whole in the field and sent: what it does
    /// instead of going to the agent as words.
    @MainActor static func typed(_ text: String, feed: ChatFeed) -> (ChatSlash, String)? {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.hasPrefix("/") else { return nil }
        let word = String(trimmed.prefix { !$0.isWhitespace })
        guard let command = own(feed).first(where: { $0.name == word }) else { return nil }
        return (command, trimmed.dropFirst(word.count).trimmingCharacters(in: .whitespaces))
    }
}
