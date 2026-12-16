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
        if let terminal = host.terminals[id] {
            // A chat goes on as its agent's own program, and back; a Terminal of
            // Claude Code, where this computer can talk with it, goes on as a chat.
            if let form = terminal.chatForm {
                if form == "chat" {
                    Button("Continue as Terminal", systemImage: "apple.terminal") {
                        terminal.chatFeed().continueAs("terminal")
                    }
                } else {
                    Button("Continue as Chat", systemImage: "bubble.left.and.text.bubble.right") {
                        terminal.chatFeed().continueAs("chat")
                    }
                }
            } else if terminal.facts.program == "claude" && host.canChat("claude") {
                Button("Continue as Chat", systemImage: "bubble.left.and.text.bubble.right") {
                    fleet.continueAsChat(host, id)
                }
            }
        }
        Button("Rename tab…", systemImage: "pencil") { fleet.panel = .rename(host.id, id) }
        Button("Close tab", systemImage: "xmark", role: .destructive) { fleet.closeTab(host, id: id) }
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
