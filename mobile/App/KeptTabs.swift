import Foundation
import MoonshipBridge

/// A tab whose chat this device keeps (`KeptChats`), as its computer told of it last. After a restart it is
/// there to be opened before that computer answers, or while it is away.
struct KeptTab: Codable, Equatable {
    let id: TerminalID
    /// What names its conversation, and whether that is a chat of its own.
    let chat: String
    let own: Bool
    let name, title, program, app, folder: String
    let profile: String?
}

extension Computer {
    /// Those that are shown as chats, and of whose something is kept.
    var keptTabs: [KeptTab] {
        layout.ordered.compactMap { tab in
            guard let terminal = terminals[tab], terminal.talkForm != .terminal, let chat = terminal.conversation,
                terminal.openChat == nil || terminal.chatForm != "terminal", KeptChats.shared.holds(chat, on: id)
            else { return nil }
            let facts = terminal.facts
            return KeptTab(
                id: tab, chat: chat, own: terminal.chatID != nil, name: facts.name, title: facts.title,
                program: facts.program, app: facts.app, folder: facts.folder, profile: layout.profiles[tab])
        }
    }

    /// They stand here as after a connection that was lost, until this computer tells what is open there.
    func stands(with tabs: [KeptTab]) {
        guard !tabs.isEmpty, terminals.isEmpty, layout.rows.isEmpty, profile.mode == .moonship else { return }
        var layout = Sidebar()
        for tab in tabs {
            layout.rows.append(.terminal(tab.id))
            if tab.own { layout.chats[tab.id] = tab.chat } else { layout.talks[tab.id] = tab.chat }
            layout.profiles[tab.id] = tab.profile
            var facts = Facts(id: tab.id)
            (facts.name, facts.title, facts.folder) = (tab.name, tab.title, tab.folder)
            (facts.program, facts.app) = (tab.program, tab.app)
            self.facts[tab.id] = facts
            let terminal = Terminal(id: tab.id, host: self)
            terminal.menuName = tab.name.isEmpty ? (tab.program as NSString).lastPathComponent : tab.name
            terminal.firstFolder = tab.folder
            terminals[tab.id] = terminal
        }
        self.layout = layout
        if let selected { enterTalk(selected) }
    }
}
