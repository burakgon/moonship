import MoonshipBridge
import SwiftUI

extension Computer {
    var statusLabel: LocalizedStringKey {
        switch state {
        case .online: "Connected"
        case .dialing: "Connecting"
        case .idle: "Disconnected"
        case .suspended: "Offline"
        case .verify: "Verify identity"
        case .login: "Sign in"
        case .stopped: "Stopped"
        case .replaced: "Review terminals"
        }
    }
    var statusColor: Color {
        switch state {
        case .online: StatusInk.finished.color
        case .verify, .login, .replaced, .suspended, .dialing: StatusInk.waiting.color
        case .idle: .secondary
        case .stopped: StatusInk.error.color
        }
    }
}

extension Facts {
    var accent: Color {
        if exitStatus != nil { return .secondary }
        switch attentionStatus {
        case "blocked": return StatusInk.waiting.color
        case "done": return StatusInk.finished.color
        case "working": return StatusInk.working.color
        case "error": return StatusInk.error.color
        default: return .secondary
        }
    }
    var glyph: String {
        if exitStatus != nil { return "stop.circle" }
        if questions > 0 && attentionKind == "question" { return "questionmark.bubble.fill" }
        if conversation { return "bubble.left.and.bubble.right" }
        switch attentionStatus {
        case "blocked": return "hand.raised.fill"
        case "done": return "checkmark.circle"
        case "working": return "waveform"
        case "error": return "exclamationmark.triangle"
        default: return app.isEmpty ? "terminal" : "sparkle"
        }
    }
    var subtitle: String { statusLine(includeApp: true) }
    func statusLine(includeApp: Bool) -> String {
        if exitStatus != nil { return String(localized: "Exited") }
        if !attentionStatus.isEmpty {
            let word: String =
                switch attentionStatus {
                case "working": String(localized: "Working")
                case "blocked":
                    switch attentionKind {
                    case "question": String(localized: "Needs a reply")
                    case "permission": String(localized: "Needs approval")
                    case "auth": String(localized: "Sign in required")
                    default: String(localized: "Waiting for you")
                    }
                case "done": String(localized: "Done")
                case "idle": String(localized: "Idle")
                case "error": String(localized: "Error")
                default: status
                }
            let source = inferred ? " · " + String(localized: "Inferred") : ""
            return (app.isEmpty || !includeApp ? "" : app + " · ") + word + source
        }
        if !folder.isEmpty { return (folder as NSString).lastPathComponent }
        return program.isEmpty ? "#\(id)" : program
    }
}

/// Keep changes to the pane's title, status and unread count outside
/// an open menu. UIKit cancels an in-progress submenu transition when
/// even a sibling submenu is replaced.
struct PaneOptions: View, Equatable {
    let terminal: Terminal
    let host: Computer
    nonisolated static func == (a: Self, b: Self) -> Bool { a.terminal === b.terminal && a.host === b.host }
    var body: some View {
        Menu {
            TerminalMenu(host: host, id: terminal.id)
        } label: {
            Image(systemName: "ellipsis").dynamicTypeSize(...DynamicTypeSize.xxxLarge).frame(
                width: 44, height: 44
            )
            .accessibilityLabel("Pane options")
        }
        .accessibilityIdentifier("pane-options-\(terminal.id)")
    }
}

struct TerminalMenu: View {
    let host: Computer
    let id: TerminalID
    /// The workspace's places too; on a phone they are in the tabs' sheet
    /// (0.31), and this menu holds what is the chat's and the tab's.
    var places = true
    @Environment(Fleet.self) private var fleet
    var body: some View {
        if let terminal = host.terminals[id], terminal.showsChatView {
            ChatMenuItems(host: host, terminal: terminal, feed: terminal.chatFeed())
        }
        Button("Find", systemImage: "magnifyingglass") {
            fleet.select(host, id)
            host.terminals[id]?.isFinding = true
        }
        // The project's files on a Moonship computer, as the desktop's panel;
        // elsewhere the computer's folders.
        if places || host.profile.mode != .moonship {
            Button("Files", systemImage: "folder") {
                fleet.panel = host.profile.mode == .moonship ? .project(host.id, id) : .files(host.id, id)
            }
            Button("Browser", systemImage: "globe") { fleet.panel = .browser(host.id) }
        }
        Button("Screens", systemImage: "display") { fleet.panel = .live(host.id, nil) }
        Button("Full screen", systemImage: "arrow.up.left.and.arrow.down.right") { host.toggleFullScreen(id) }
        Divider()
        if let form = host.terminals[id]?.talkSwitch {
            Button(form.shown, systemImage: form.symbol) { host.showTalk(id, as: form) }
        } else if let form = host.otherForm(of: id) {
            Button(form.title(chat: host.terminals[id]?.chatID != nil), systemImage: form.symbol) {
                fleet.changeForm(host, id)
            }
        }
        Button("Rename tab…", systemImage: "pencil") { fleet.panel = .rename(host.id, id) }
        Button("Close tab", systemImage: "xmark", role: .destructive) { fleet.closeTab(host, id: id) }
    }
}

/// The two forms of one conversation with an agent: a chat, or the agent's
/// own program in the Terminal.
enum ConversationForm: String {
    case chat, terminal

    /// A followed conversation is only shown in the other form: nothing stops.
    var shown: LocalizedStringKey { self == .chat ? "Show as Chat" : "Show Terminal" }
    /// A chat's other form has the same words; what it costs, the question
    /// says. A Terminal of Claude Code on a computer before 0.19 goes on as a
    /// chat.
    func title(chat: Bool) -> LocalizedStringKey { chat ? shown : "Continue as Chat" }
    /// The question's yes, while the agent works.
    func stop(chat: Bool) -> LocalizedStringKey {
        guard chat else { return "Stop and Continue as Chat" }
        return self == .chat ? "Stop and Show as Chat" : "Stop and Show Terminal"
    }
    var symbol: String { self == .chat ? "bubble.left.and.text.bubble.right" : "apple.terminal" }
    /// Its one word on the bar (0.31): "Chat", "Terminal".
    var word: LocalizedStringKey { self == .chat ? "Chat" : "Terminal" }
}

extension Terminal {
    /// Its program's conversation goes on there and the computer can show it
    /// as a chat (0.19): a chat of its own is not followed.
    var followed: Bool { chatID == nil && host?.layout.talks[id] != nil }

    /// The chat view covers the Terminal: a chat in its chat form, or a
    /// followed conversation shown as one.
    var showsChatView: Bool { chatID == nil ? talkShown : chatForm == "chat" }

    /// A followed conversation is shown as a chat: not once the Terminal holds a chat of its own.
    var talkInView: Bool { chatID == nil && talkShown }

    /// What this phone keeps written words under: the chat's id, or the
    /// followed conversation's session.
    var conversation: String? { chatID ?? host?.layout.talks[id] }

    /// The view a press shows: while the chat view is up, also when the
    /// computer stops naming the Terminal for a moment.
    var talkSwitch: ConversationForm? { chatID != nil ? nil : talkShown ? .terminal : followed ? .chat : nil }
}

extension Computer {
    /// The form the conversation in a tab can go on in: a chat as its agent's
    /// own program, and back; a Terminal of Claude Code as a chat, where this
    /// computer can talk with it.
    func otherForm(of id: TerminalID) -> ConversationForm? {
        guard let terminal = terminals[id], terminal.facts.exitStatus == nil else { return nil }
        if let form = terminal.chatForm { return form == "chat" ? .terminal : .chat }
        let program = AgentName.program(terminal.facts)
        return Self.continuesAsChat(program, chats: canChat(program), follows: followsConversations) ? .chat : nil
    }

    /// The form a followed conversation opens in here: the last one chosen.
    var talkDefault: ConversationForm { profile.talkForm == "terminal" ? .terminal : .chat }

    /// A tab comes into view: its followed conversation shows in the form it
    /// had, or this computer's default; anything else, as the Terminal. Not
    /// called again while it stays in view, so the view never turns by itself.
    func enterTalk(_ id: TerminalID) {
        guard let terminal = terminals[id] else { return }
        guard terminal.followed else {
            terminal.talkShown = false
            return
        }
        let form = terminal.talkForm ?? talkDefault
        terminal.talkForm = form
        show(terminal, form)
    }

    /// A person switches the view: nothing goes to the computer. The form is
    /// kept for the Terminal and, chosen with the switch, is the next default.
    func showTalk(_ id: TerminalID, as form: ConversationForm, choosing: Bool = true) {
        guard let terminal = terminals[id] else { return }
        terminal.talkForm = form
        show(terminal, form)
        guard choosing else { return }
        let saved = form == .terminal ? "terminal" : nil
        if profile.talkForm != saved {
            profile.talkForm = saved
            changed?()
        }
    }

    /// The followed conversation ended: the Terminal shows again.
    func endTalk(_ id: TerminalID) {
        guard let terminal = terminals[id], terminal.talkShown else { return }
        show(terminal, .terminal)
    }

    private func show(_ terminal: Terminal, _ form: ConversationForm) {
        if form == .chat { terminal.forgetEndedChat() }
        guard terminal.talkShown != (form == .chat) else { return }
        // Keys held on the Terminal end there; the field has a keyboard of its own.
        terminal.endKeyPresses()
        terminal.keyboard = false
        if form == .chat && terminal.isFinding { terminal.endFind() }
        terminal.talkShown = form == .chat
    }

    /// Claude Code in a Terminal goes on as a chat only where the computer
    /// follows no conversations (before 0.19). One that follows shows them
    /// and never takes one over, also while it stops naming a Terminal for a
    /// moment.
    static func continuesAsChat(_ program: String, chats: Bool, follows: Bool) -> Bool {
        program == "claude" && chats && !follows
    }

    /// Whether the agent in a tab works or waits for an answer: a change of
    /// form stops what it does.
    func atWork(_ id: TerminalID) -> Bool {
        guard let facts = facts[id], facts.exitStatus == nil else { return false }
        return facts.attentionStatus == "working" || facts.attentionStatus == "blocked"
    }
}

/// A change of form that waits for a yes: the agent is at work.
struct FormQuestion {
    let computer: UUID
    let terminal: TerminalID
    let form: ConversationForm
}

extension Fleet {
    /// The conversation in a tab goes on in its other form. An agent at work
    /// is never stopped for it without a yes.
    func changeForm(_ host: Computer, _ id: TerminalID) {
        guard host.canInteract, let form = host.otherForm(of: id) else { return }
        // A chat whose turn goes on through it changes at once.
        if host.atWork(id) && host.terminals[id]?.chatFeedKeepsItsTurn != true {
            formQuestion = FormQuestion(computer: host.id, terminal: id, form: form)
        } else {
            go(on: host, id, as: form)
        }
    }

    func answer(_ question: FormQuestion) {
        formQuestion = nil
        guard let host = computers.first(where: { $0.id == question.computer }), host.canInteract,
            host.otherForm(of: question.terminal) == question.form
        else { return }
        go(on: host, question.terminal, as: question.form)
    }

    private func go(on host: Computer, _ id: TerminalID, as form: ConversationForm) {
        guard let terminal = host.terminals[id], let bridge = host.bridge else { return }
        // A chat stops its own turn first.
        if terminal.chatForm == "chat" {
            terminal.chatFeed().continueAs("terminal")
            return
        }
        // Nor is one whose turn goes on through it stopped to come back.
        if terminal.chatFeedKeepsItsTurn {
            terminal.chatFeed().continueAs("chat")
            return
        }
        Task {
            do {
                // One Esc, as a person stops it there, and its word that it stopped:
                // a second would open Claude Code's own history of messages.
                if host.atWork(id) {
                    try bridge.write(to: id, Data([0x1b]))
                    for _ in 0..<80 where host.atWork(id) { try await Task.sleep(for: .milliseconds(100)) }
                }
                if terminal.chatForm != nil {
                    // Its program there would be cut in the middle: the computer knows only of a chat's own turn.
                    guard !host.atWork(id) else {
                        notice = ChatWords.local("Claude Code is working: stop it first.")
                        return
                    }
                    terminal.chatFeed().continueAs("chat")
                    return
                }
                // The new tab takes the old one's place and comes to the front.
                guard case .opened(let chat) = try await bridge.request(.asChat(id)) else { return }
                select(host, chat)
            } catch {
                notice = ChatWords.local(error.localizedDescription)
            }
        }
    }
}

/// In the bar over an agent's tab: the conversation's other form, a press away.
struct FormButton: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let question = fleet.formQuestion.flatMap {
            $0.terminal == terminal.id && $0.computer == host.id ? $0 : nil
        }
        Group {
            // A followed conversation: the view only, at once, also offline.
            if let form = terminal.talkSwitch {
                Button {
                    host.showTalk(terminal.id, as: form)
                } label: {
                    FormWord(form: form)
                }
                .tint(.primary).accessibilityLabel(Text(form.shown))
            } else if let form = host.otherForm(of: terminal.id) {
                Button {
                    fleet.changeForm(host, terminal.id)
                } label: {
                    FormWord(form: form)
                }
                .tint(.primary).disabled(!host.canInteract)
                .accessibilityLabel(Text(form.title(chat: terminal.chatID != nil)))
            }
        }
        .accessibilityIdentifier("change-form")
        // The menu's "Continue as Chat" asks here, too.
        .confirmationDialog(
            "\(AgentName.title(terminal.facts)) is not done yet.",
            isPresented: Binding(get: { question != nil }, set: { if !$0 { fleet.formQuestion = nil } }),
            titleVisibility: .visible, presenting: question
        ) { question in
            Button(question.form.stop(chat: terminal.chatID != nil)) { fleet.answer(question) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("This stops what it does now. The conversation goes on from there.")
        }
    }
}

/// A form's symbol and its word, as a bar's button shows them.
private struct FormWord: View {
    let form: ConversationForm
    var body: some View {
        HStack(spacing: 5) {
            Image(systemName: form.symbol)
            Text(form.word)
        }
        .fixedSize()
    }
}

extension Side {
    var title: LocalizedStringKey {
        switch self {
        case .left: "Left"
        case .right: "Right"
        case .up: "Above"
        case .down: "Below"
        }
    }
    var symbol: String {
        switch self {
        case .left: "arrow.left"
        case .right: "arrow.right"
        case .up: "arrow.up"
        case .down: "arrow.down"
        }
    }
}

extension Fleet {
    func nextWaitingAgent() {
        let waiting = computers.filter(\.online).flatMap { host in
            host.layout.ordered.filter { host.facts[$0]?.attentionStatus == "blocked" }.map { (host, $0) }
        }
        guard !waiting.isEmpty else {
            compactColumn = .sidebar
            return
        }
        let current = waiting.firstIndex { $0.0 === self.current && $0.1 == currentTerminal?.id }
        let next = waiting[current.map { ($0 + 1) % waiting.count } ?? 0]
        select(next.0, next.1)
    }
}
