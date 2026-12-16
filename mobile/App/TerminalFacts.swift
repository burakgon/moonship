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
    @Environment(Fleet.self) private var fleet
    var body: some View {
        Button("Find", systemImage: "magnifyingglass") {
            fleet.select(host, id)
            host.terminals[id]?.isFinding = true
        }
        // The project's files on a Moonship computer, as the desktop's panel;
        // elsewhere the computer's folders.
        Button("Files", systemImage: "folder") {
            fleet.panel = host.profile.mode == .moonship ? .project(host.id, id) : .files(host.id, id)
        }
        Button("Browser", systemImage: "globe") { fleet.panel = .browser(host.id) }
        Button("Screens", systemImage: "display") { fleet.panel = .live(host.id, nil) }
        Button("Full screen", systemImage: "arrow.up.left.and.arrow.down.right") { host.toggleFullScreen(id) }
        Divider()
        if let form = host.otherForm(of: id) {
            Button(form.title, systemImage: form.symbol) { fleet.changeForm(host, id) }
        }
        Button("Rename tab…", systemImage: "pencil") { fleet.panel = .rename(host.id, id) }
        Button("Close tab", systemImage: "xmark", role: .destructive) { fleet.closeTab(host, id: id) }
    }
}

/// The two forms of one conversation with an agent: a chat, or the agent's
/// own program in the Terminal.
enum ConversationForm: String {
    case chat, terminal

    var title: LocalizedStringKey { self == .chat ? "Continue as Chat" : "Continue as Terminal" }
    var symbol: String { self == .chat ? "bubble.left.and.text.bubble.right" : "apple.terminal" }
}

extension Computer {
    /// The form the conversation in a tab can go on in: a chat as its agent's
    /// own program, and back; a Terminal of Claude Code as a chat, where this
    /// computer can talk with it.
    func otherForm(of id: TerminalID) -> ConversationForm? {
        guard let terminal = terminals[id], terminal.facts.exitStatus == nil else { return nil }
        if let form = terminal.chatForm { return form == "chat" ? .terminal : .chat }
        return AgentName.program(terminal.facts) == "claude" && canChat("claude") ? .chat : nil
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
        if host.atWork(id) {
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
        if let form = host.otherForm(of: terminal.id) {
            let question = fleet.formQuestion.flatMap {
                $0.terminal == terminal.id && $0.computer == host.id ? $0 : nil
            }
            Button(form.title, systemImage: form.symbol) { fleet.changeForm(host, terminal.id) }
                .tint(.primary).disabled(!host.canInteract)
                .accessibilityIdentifier("change-form")
                .confirmationDialog(
                    "\(AgentName.title(terminal.facts)) is not done yet.",
                    isPresented: Binding(get: { question != nil }, set: { if !$0 { fleet.formQuestion = nil } }),
                    titleVisibility: .visible, presenting: question
                ) { question in
                    Button(question.form == .chat ? "Stop and Continue as Chat" : "Stop and Continue as Terminal") {
                        fleet.answer(question)
                    }
                    Button("Cancel", role: .cancel) {}
                } message: { _ in
                    Text("This stops what it does now. The conversation goes on from there.")
                }
        }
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
