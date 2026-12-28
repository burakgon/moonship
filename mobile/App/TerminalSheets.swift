import MoonshipBridge
import SwiftUI

/// Closing a tab, or all the tabs of one row, asked by the system's own question
/// over whatever is in front: from a tab's menu, the session's "…", a row of the
/// list or ⌘W.
/// `Panel.close` holds what is asked.
struct CloseQuestion: ViewModifier {
    /// Nothing else is shown over the window: a sheet that was in front is away.
    let ready: Bool
    @Environment(Fleet.self) private var fleet
    /// What closing the tab would end, read before it is asked.
    @State private var closing: Closing?

    private func host(_ id: UUID) -> Computer? { fleet.computers.first { $0.id == id } }

    /// The close asked now, once what it ends is read.
    private var asked: Closing? {
        guard ready, let closing, closing.tab == closeAsked else { return nil }
        return closing
    }

    func body(content: Content) -> some View {
        content
            // An alert: a dialog's arrow would point at whatever stands in the
            // middle, another tab's row in the list.
            .alert(
                asked.map { Text("Close “\($0.name)”?") } ?? Text(verbatim: ""),
                isPresented: Binding(
                    get: { asked != nil },
                    set: { if !$0 { fleet.cancelCloseConfirmation() } }),
                presenting: asked
            ) { closing in
                let several = closing.tab.others.count + 1
                Button(several > 1 ? "Close \(several) Tabs" : "Close Tab", role: .destructive) {
                    close(closing, helpers: closing.helpers)
                }
                .accessibilityIdentifier("confirm-close")
                if !closing.helpers.isEmpty {
                    Button("Keep Its Helpers") { close(closing, helpers: []) }
                        .accessibilityIdentifier("confirm-close-alone")
                }
                Button("Cancel", role: .cancel) { fleet.cancelCloseConfirmation() }
                    .accessibilityIdentifier("cancel-close")
            } message: { closing in
                if !closing.words.isEmpty { Text(verbatim: closing.words) }
            }
            .task(id: closeAsked) {
                guard let closeAsked, let host = host(closeAsked.host) else {
                    closing = nil
                    return
                }
                closing = await Closing.read(host, id: closeAsked.id, with: closeAsked.others)
            }
    }

    /// The close the window asks about now, before what it ends is read.
    private var closeAsked: TabAsked? {
        guard case .close(let host, let id, let others) = fleet.panel else { return nil }
        return TabAsked(host: host, id: id, others: others)
    }

    private func close(_ closing: Closing, helpers: [TerminalID]) {
        guard let host = host(closing.tab.host) else { return }
        // One of them may have ended since it was asked.
        let there = { (id: TerminalID) in host.terminals[id] != nil }
        let tabs = ([closing.tab.id] + closing.tab.others).filter(there)
        guard let first = tabs.first else { return }
        if !fleet.prepareClose(host, id: first, with: Array(tabs.dropFirst()), helpers: helpers.filter(there)) {
            fleet.unclosed = Unclosed(host: host, name: closing.name)
        }
    }
}

/// A tab a question is about.
struct TabAsked: Hashable {
    let host: UUID
    let id: TerminalID
    /// Those that close as one with it.
    var others = [TerminalID]()
}

extension Terminal {
    /// Words or files in one of its fields, notes on a plan, or messages that
    /// wait in its chat, which nobody has yet: they go with the tab.
    var holdsWords: Bool {
        let chat = openChat?.writing ?? conversation.map(ChatWriting.of)
        return ChatAsk.words(unsent) != nil || ChatAsk.words(agent.body) != nil || chat?.holdsWords == true
            || chat?.plans.holdsWords == true || openChat?.queued.isEmpty == false
    }
}

/// What closing a tab would end, said in its question: a program at work,
/// its helpers, what was not sent, or only the client where a multiplexer
/// keeps the session.
struct Closing {
    let tab: TabAsked
    let name: String
    /// Every helper under it, in the list's order: they close with it unless
    /// the person keeps them.
    let helpers: [TerminalID]
    let words: String

    @MainActor static func read(_ host: Computer, id: TerminalID, with others: [TerminalID] = []) async -> Closing {
        let tabs = [id] + others
        var helpers = [TerminalID]()
        if host.profile.mode == .moonship {
            var tree = Set(tabs)
            for child in host.layout.ordered where !tabs.contains(child) {
                if let parent = host.layout.parents[child], tree.contains(parent) {
                    tree.insert(child)
                    helpers.append(child)
                }
            }
        }
        var lines = [String]()
        for tab in tabs {
            var (program, running) = ("", true)
            if host.profile.mode == .moonship,
                case .foreground(let name, let busy) = try? await host.request(.foreground(tab))
            {
                (program, running) = (name, busy)
            }
            var line: String?
            if host.shells.targets[tab]?.program != nil {
                line = String(localized: "This detaches the client. The session stays on the computer.")
            } else if running {
                line =
                    program.isEmpty
                    ? String(localized: "Closing this Terminal may end running work.")
                    : String(localized: "\(AgentName.title(program)) is running.")
            }
            if let line, !lines.contains(line) { lines.append(line) }
        }
        if !helpers.isEmpty {
            lines.append(
                helpers.count == 1
                    ? String(localized: "Its helper closes with it.")
                    : String(localized: "Its \(helpers.count) helpers close with it."))
        }
        if (tabs + helpers).contains(where: { host.terminals[$0]?.holdsWords == true }) {
            lines.append(String(localized: "What you wrote there and did not send is lost."))
        }
        return Closing(
            tab: TabAsked(host: host.id, id: id, others: others), name: host.called(id), helpers: helpers,
            words: lines.joined(separator: "\n"))
    }
}
