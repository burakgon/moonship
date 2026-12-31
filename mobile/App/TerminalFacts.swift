import MoonshipBridge
import SwiftUI

extension Facts {
    var glyph: String {
        if exitStatus != nil { return "stop.circle" }
        if sleep == .asleep || sleep == .waking { return "moon.zzz" }
        if questions > 0 && attentionKind == "question" { return "questionmark.bubble.fill" }
        if conversation { return "bubble.left.and.bubble.right" }
        switch attentionStatus {
        case "blocked": return "hand.raised.fill"
        case "done": return "checkmark.circle"
        case "working": return "waveform"
        case "error": return "exclamationmark.triangle"
        default: return app.isEmpty ? "apple.terminal" : "sparkle"
        }
    }
    /// How it goes, in the words its row in the list has.
    var subtitle: String {
        if exitStatus != nil { return String(localized: "Ended") }
        if sleep.off { return (app.isEmpty ? "" : app + " · ") + sleepLine() }
        if !attentionStatus.isEmpty {
            let word: String =
                switch attentionStatus {
                case "working": String(localized: "Working")
                case "blocked":
                    switch attentionKind {
                    case "question": String(localized: "Needs your answer")
                    case "permission": String(localized: "Needs your approval")
                    case "auth": String(localized: "Sign in to continue")
                    default: String(localized: "Waiting for you")
                    }
                case "done": String(localized: "Done")
                case "idle": String(localized: "Idle")
                case "error": String(localized: "Stopped with an error")
                default: status
                }
            let source = inferred ? " · " + String(localized: "Inferred") : ""
            return (app.isEmpty ? "" : app + " · ") + word + source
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
            Image(systemName: "ellipsis").frame(width: 40, height: 36).contentShape(.rect)
                .accessibilityLabel("Pane Options")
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
            host.terminals[id]?.startFind()
        }
        if places || host.profile.mode != .moonship {
            Button("Files", systemImage: "folder") { fleet.openFiles(of: id, on: host) }
            Button("Browser", systemImage: "globe") { fleet.panel = .browser(host.id) }
        }
        DevicesItem(host: host)
        if host.hasScreens {
            Button("Screens", systemImage: "display") { fleet.panel = .live(host.id) }
        }
        Button("Full Screen", systemImage: "arrow.up.left.and.arrow.down.right") { host.toggleFullScreen(id) }
        Divider()
        if let form = host.terminals[id]?.talkSwitch {
            Button(form.shown, systemImage: form.symbol) { host.showTalk(id, as: form) }
        } else if let terminal = host.terminals[id], terminal.supportsChat {
            let form: ConversationForm = terminal.showingChat ? .terminal : .chat
            Button(form.shown, systemImage: form.symbol) { terminal.showChat(form == .chat) }
        } else if let form = host.otherForm(of: id) {
            Button(form.title(chat: host.terminals[id]?.chatID != nil), systemImage: form.symbol) {
                fleet.changeForm(host, id)
            }
        }
        Button("Rename Tab…", systemImage: "pencil") { fleet.rename(id, on: host) }
        if let terminal = host.terminals[id] {
            CopyNumberItem(host: host, id: id, say: fleet.sleepVoice(in: terminal))
            SleepItem(host: host, terminals: [id], say: fleet.sleepVoice(in: terminal))
        }
        Button("Close Tab", systemImage: "xmark", role: .destructive) {
            fleet.closeTab(host, id: id, file: false)
        }
    }
}

/// Under a tab's name in its menu: the number of its Terminal, which an agent
/// is told to ask or to read it by. Over plain SSH it has none.
struct CopyNumberItem: View {
    let host: Computer
    let id: TerminalID
    let say: SleepVoice

    var body: some View {
        if host.profile.mode == .moonship {
            Button("Copy Terminal Number", systemImage: "doc.on.doc") { copy() }.accessibilityIdentifier("tab-number")
        }
    }

    func copy(to board: UIPasteboard = .general) {
        board.string = String(id)
        _ = say(String(localized: "Copied"), false, nil)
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
    var symbol: String { self == .chat ? "bubble.left" : "apple.terminal" }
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

    /// A conversation covers the Terminal, with a field of its own at its
    /// foot: a chat, or what two agents say to each other.
    var reads: Bool { showsChatView || chatID == nil && showingChat }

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
        terminal.talkEntered = true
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
        reconcile()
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
        reconcile()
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
    /// Asked from the switch: the question stands at it.
    var atSwitch = false
}

extension Fleet {
    /// The conversation in a tab goes on in its other form. An agent at work
    /// is never stopped for it without a yes.
    func changeForm(_ host: Computer, _ id: TerminalID, atSwitch: Bool = false) {
        guard host.canInteract, let form = host.otherForm(of: id) else { return }
        // A chat whose turn goes on through it changes at once.
        if host.atWork(id) && host.terminals[id]?.chatFeedKeepsItsTurn != true {
            formQuestion = FormQuestion(computer: host.id, terminal: id, form: form, atSwitch: atSwitch)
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
        // It may not have been looked at yet, and is opened then.
        func goes(on form: String) {
            terminal.goOnWithChat()
            terminal.chatFeed().continueAs(form)
        }
        // A chat stops its own turn first.
        if terminal.chatForm == "chat" { return goes(on: "terminal") }
        // Nor is one whose turn goes on through it stopped to come back.
        if terminal.chatFeedKeepsItsTurn { return goes(on: "chat") }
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
                    return goes(on: "chat")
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

/// What a press of the Chat/Terminal switch does in a tab: the form it
/// shows, and its words. A followed conversation, and one of two agents,
/// change only the view, at once and also offline; a chat or Claude Code in
/// a Terminal goes on in its other form, asked first while the agent works.
struct FormSwitch {
    private enum Change { case followed, asked, form }
    let form: ConversationForm
    let words: LocalizedStringKey
    private let change: Change

    @MainActor init?(host: Computer, terminal: Terminal) {
        if let form = terminal.talkSwitch {
            self.form = form
            change = .followed
            words = form.shown
        } else if terminal.supportsChat {
            form = terminal.showingChat ? .terminal : .chat
            change = .asked
            words = form.shown
        } else if let form = host.otherForm(of: terminal.id) {
            self.form = form
            change = .form
            words = form.title(chat: terminal.chatID != nil)
        } else {
            return nil
        }
    }

    /// The form the tab shows now.
    var shown: ConversationForm { form == .chat ? .terminal : .chat }

    @MainActor func enabled(_ host: Computer) -> Bool { change != .form || host.canInteract }

    @MainActor func press(_ host: Computer, _ terminal: Terminal, fleet: Fleet) {
        switch change {
        case .followed: host.showTalk(terminal.id, as: form)
        case .asked: terminal.showChat(form == .chat)
        case .form: fleet.changeForm(host, terminal.id, atSwitch: true)
        }
    }
}

/// One side of the switch in the bar's group at the foot of a Duo's column
/// (0.33): Chat and Terminal, the one shown lit. A press on the other one
/// changes the form.
struct FormToggle: View {
    let host: Computer
    let terminal: Terminal
    let side: ConversationForm
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if let change = FormSwitch(host: host, terminal: terminal) {
            let on = change.shown == side
            Toggle(
                isOn: Binding(
                    get: { on },
                    set: { if $0 && !on { change.press(host, terminal, fleet: fleet) } })
            ) {
                Label(side.word, systemImage: side.symbol)
            }
            .disabled(!on && !change.enabled(host))
            // The lit side says what it is; the other what a press does.
            .accessibilityLabel(on ? Text(side.word) : Text(change.words))
            .accessibilityAddTraits(on ? .isSelected : [])
            .accessibilityIdentifier(on ? "form-shown" : "change-form")
            .modifier(FormQuestionDialog(host: host, atSwitch: true, asks: !on))
        }
    }
}

/// The switch as one control, the other form's: pinned beside the keyboard
/// on a Duo's cover while it is up.
struct FormKey: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if let change = FormSwitch(host: host, terminal: terminal) {
            Button {
                change.press(host, terminal, fleet: fleet)
            } label: {
                Label(change.form.word, systemImage: change.form.symbol)
            }
            .disabled(!change.enabled(host))
            .accessibilityLabel(Text(change.words))
            .accessibilityIdentifier("change-form")
            .modifier(FormQuestionDialog(host: host, atSwitch: true))
        }
    }
}

/// The switch where no column holds the bar's items, as on an iPhone: a
/// round control beside the foot of the work, the field's or the keys'.
struct FormCircle: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if let change = FormSwitch(host: host, terminal: terminal) {
            GlassCircle(Text(change.words), systemImage: change.form.symbol) {
                change.press(host, terminal, fleet: fleet)
            }
            .disabled(!change.enabled(host))
            .accessibilityIdentifier("change-form")
            .modifier(FormQuestionDialog(host: host, atSwitch: true))
        }
    }
}

/// A chat's foot where no column holds the switch, as on an iPhone: the
/// round control left of the field, or of what stands in its place. With
/// the field, the Keyboard key of a Duo's cover raises the keyboard.
struct FormBeside: ViewModifier {
    let host: Computer
    let terminal: Terminal
    var field: FocusState<Bool>.Binding?
    @Environment(\.toolbarVerticalEdge) private var barEdge

    func body(content: Content) -> some View {
        HStack(alignment: .bottom, spacing: Measure.gap) {
            if barEdge == nil && FormSwitch(host: host, terminal: terminal) != nil {
                // Level with the field, in the foot's own margins.
                FormCircle(host: host, terminal: terminal)
            }
            content
        }
        .onReceive(NotificationCenter.default.publisher(for: .raiseChatField)) { note in
            if (note.object as? Terminal) === terminal { field?.wrappedValue = true }
        }
    }
}

extension Notification.Name {
    /// The Keyboard key of a Duo's cover, for a chat in front: its field
    /// takes the keyboard. The object is the chat's Terminal.
    static let raiseChatField = Notification.Name("raise-chat-field")
}

/// A change of form while the agent works stops what it does: the system's
/// question first. Asked from the switch it stands at the switch; from a
/// tab's menu, in the middle of the session.
struct FormQuestionDialog: ViewModifier {
    let host: Computer
    /// The switch's own question, not the session's.
    var atSwitch = false
    /// Of the switch's two sides, only the one a press changes to asks.
    var asks = true
    @Environment(Fleet.self) private var fleet

    func body(content: Content) -> some View {
        let question = fleet.formQuestion.flatMap {
            asks && $0.computer == host.id && $0.atSwitch == atSwitch ? $0 : nil
        }
        let facts = question.flatMap { host.terminals[$0.terminal]?.facts }
        let title = Text("\(facts.map(AgentName.title) ?? "") is not done yet")
        let message = Text("This stops what it does now. The conversation goes on from there.")
        let item = Binding(get: { question }, set: { if $0 == nil { fleet.formQuestion = nil } })
        if atSwitch {
            content.askBeside(title, item: item, message: message) { answer(to: $0) }
        } else {
            content.askInMiddle(title, item: item, message: message) { answer(to: $0) }
        }
    }

    private func answer(to question: FormQuestion) -> some View {
        Button(question.form.stop(chat: host.terminals[question.terminal]?.chatID != nil), role: .destructive) {
            fleet.answer(question)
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
    /// The tabs that wait for the person on every computer reached, in their
    /// order: Next Waiting goes through them, and its badge counts them.
    var waitingAgents: [(Computer, TerminalID)] {
        computers.filter(\.online).flatMap { host in
            host.layout.ordered.filter { host.facts[$0]?.attentionStatus == "blocked" }.map { (host, $0) }
        }
    }

    func nextWaitingAgent() {
        let waiting = waitingAgents
        guard !waiting.isEmpty else {
            compactColumn = .sidebar
            return
        }
        let current = waiting.firstIndex { $0.0 === self.current && $0.1 == currentTerminal?.id }
        let next = waiting[current.map { ($0 + 1) % waiting.count } ?? 0]
        select(next.0, next.1)
    }
}
