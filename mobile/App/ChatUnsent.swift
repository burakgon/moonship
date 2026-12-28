import MoonshipBridge
import SwiftUI
import UniformTypeIdentifiers

extension Terminal {
    /// Its chat goes on, in sight or not, with the conversation its computer
    /// names here now: what waited on this phone for it goes.
    func goOnWithChat() {
        let feed = chatFeed(), id = id
        feed.attach(host?.bridge)
        feed.showTerminal = { [weak host] in host?.showTalk(id, as: .terminal, choosing: false) }
        feed.followed = { [weak host] in
            guard let terminal = host?.terminals[id], terminal.chatID == nil else { return nil }
            return terminal.followed
        }
        guard let chat = conversation else { return }
        feed.goOn(with: chat)
        // What is asked from here on is meant for that one.
        feed.session.meant = followed ? chat : nil
        feed.resume(chat: chat)
    }
}

extension Computer {
    /// What is written in a chat is for the conversation its Terminal shows
    /// now. What waited for the computer goes as it is reached, and not only
    /// once somebody opens the chat again.
    func chatsGoOn() {
        for terminal in terminals.values {
            let chat = terminal.conversation
            // One that waits for the conversation before is refused there,
            // and stands in the field again.
            let before = terminal.openChat?.writing.waits == true
            terminal.openChat?.goOn(with: chat)
            terminal.openChat?.greeted()
            if before || chat.map({ ChatWriting.of($0).waits }) == true { terminal.goOnWithChat() }
        }
        unsent.look(on: self)
    }
}

/// Messages written here whose conversation ended before they could go: its
/// tab was closed at the desk, or the agent left it, while the computer was
/// out of reach. No chat shows them any more.
@MainActor @Observable
final class UnsentMessages {
    /// How long a computer has to name its conversations: one that started
    /// anew names them one after the other, as their programs are there.
    static var wait = Duration.seconds(20)
    /// Those left for later are not asked about again while the app runs.
    static var later = Set<String>()

    /// The conversations they were written for.
    private(set) var chats = [String]()
    @ObservationIgnored private var looking: Task<Void, Never>?

    static func messages(for chats: [String]) -> [ChatOutbox.Entry] { chats.flatMap { ChatWriting.of($0).outbox } }
    nonisolated static func words(_ messages: [ChatOutbox.Entry]) -> String {
        ChatWriting.joined(messages.map { $0.extras?.quoted($0.typed) ?? $0.typed })
    }

    func look(on host: Computer) {
        guard looking == nil, !left(on: host).isEmpty else { return }
        looking = Task { [weak self, weak host] in
            try? await Task.sleep(for: Self.wait)
            guard let self, let host else { return }
            looking = nil
            // Out of reach again, it says nothing of them.
            if host.online { chats = left(on: host) }
        }
    }

    private func left(on host: Computer) -> [String] {
        let waiting = ChatOutbox.waiting(on: host.id).filter { !Self.later.contains($0) }
        guard !waiting.isEmpty else { return [] }
        let named = Set(host.terminals.values.compactMap(\.conversation))
        return waiting.filter { !named.contains($0) }
    }

    /// To be pasted where they are needed: the words, and the pictures and
    /// files that were chosen for them.
    func copy(_ chats: [String], to board: UIPasteboard = .general) async {
        let messages = Self.messages(for: chats), words = Self.words(messages)
        var files = [[String: Any]]()
        for message in messages {
            for case let file? in await ChatOutbox.files(of: message) {
                let type = UTType(filenameExtension: (file.name as NSString).pathExtension) ?? .data
                files.append([type.identifier: file.bytes])
            }
        }
        var first = files.first ?? [:]
        if !words.isEmpty { first[UTType.utf8PlainText.identifier] = words }
        board.items = [first] + files.dropFirst()
        delete(chats)
    }

    func delete(_ chats: [String]) {
        for message in Self.messages(for: chats) { ChatOutbox.forget(message) }
        for chat in chats { ChatWriting.of(chat).outbox = [] }
        self.chats.removeAll(where: chats.contains)
    }

    func keep(_ chats: [String]) {
        Self.later.formUnion(chats)
        self.chats.removeAll(where: chats.contains)
    }
}

/// Says over the window which messages did not go, with their words, so that
/// they can be taken along.
struct UnsentQuestion: ViewModifier {
    let fleet: Fleet

    private struct Asked {
        let host: Computer
        let chats: [String]
        let messages: [ChatOutbox.Entry]

        var words: String {
            let words = UnsentMessages.words(messages)
            return words.count > 600 ? words.prefix(600) + "…" : words
        }
    }

    /// Not over another question or a picker, nor while the app is locked:
    /// the system shows one at a time.
    private var asked: Asked? {
        guard !fleet.locked, fleet.notice == nil, fleet.current?.notice == nil, fleet.panel == nil,
            fleet.picker.source == nil
        else { return nil }
        return fleet.computers.lazy.map { host in
            let chats = host.unsent.chats
            return Asked(host: host, chats: chats, messages: UnsentMessages.messages(for: chats))
        }.first { !$0.messages.isEmpty }
    }

    func body(content: Content) -> some View {
        let asked = asked, count = asked?.messages.count ?? 0
        content.alert(
            count == 1 ? Text("Your message was not sent") : Text("\(count) messages were not sent"),
            isPresented: Binding(
                get: { asked != nil }, set: { if !$0, let asked { asked.host.unsent.keep(asked.chats) } }),
            presenting: asked
        ) { asked in
            let unsent = asked.host.unsent
            Button(asked.messages.count == 1 ? "Copy It" : "Copy Them") { Task { await unsent.copy(asked.chats) } }
                .accessibilityIdentifier("unsent-copy")
            Button("Delete", role: .destructive) { unsent.delete(asked.chats) }
                .accessibilityIdentifier("unsent-delete")
            Button("Not Now", role: .cancel) { unsent.keep(asked.chats) }
                .accessibilityIdentifier("unsent-keep")
        } message: { asked in
            let name = fleet.computerName(asked.host)
            Text(
                verbatim: String(localized: "The conversation on \(name) ended before Moonship reached it.") + "\n\n"
                    + asked.words)
        }
    }
}
