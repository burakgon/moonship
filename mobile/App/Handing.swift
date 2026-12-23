import MoonshipBridge
import SwiftUI

/// Words on their way from a review or a file to an agent: into the field of
/// its chat, or its prompt in a Terminal, as a paste. Its tab comes to the
/// front, and sending stays the person's: they read what they send, and a
/// question is never answered by accident.
extension Computer {
    /// The agents that work in the workspace of `id`: the tab in front first,
    /// then the one the workspace opens with.
    func agents(beside id: TerminalID) -> [Terminal] {
        let row = projects.row(for: id)
        let first = [id, row.flatMap(projects.preferred(in:))].compactMap { $0 }
        let agents = (row?.terminals ?? [id]).compactMap { terminals[$0] }.filter { tab in
            guard tab.facts.exitStatus == nil else { return false }
            return tab.chatID != nil || !tab.facts.status.isEmpty && !tab.facts.conversation
        }
        return first.reduce(into: [Terminal]()) { front, id in
            if !front.contains(where: { $0.id == id }) { front += agents.filter { $0.id == id } }
        } + agents.filter { !first.contains($0.id) }
    }

    /// "Hand to Claude Code": who gets a pull request's words, where one agent
    /// works in the workspace; "an Agent" where several do, or none. Each name
    /// has a sentence of its own, as Turkish bends it.
    func handsTo(beside id: TerminalID) -> String {
        let agents = agents(beside: id)
        return switch agents.count == 1 ? AgentName.maker(agents[0].facts)?.title : nil {
        case "Claude Code": String(localized: "Hand to Claude Code")
        case "Codex": String(localized: "Hand to Codex")
        case "OpenCode": String(localized: "Hand to OpenCode")
        case "Pi": String(localized: "Hand to Pi")
        case "Antigravity": String(localized: "Hand to Antigravity")
        default: String(localized: "Hand to an Agent")
        }
    }

    /// Brings the agent to the front and puts the words where it reads them,
    /// once its field is there. None go in while the agent waits for an answer.
    /// Where a Terminal's prompt would take each line as Return they wait in
    /// the field over its keys. `written` runs once they are with the agent.
    func hand(_ text: String, to agent: Terminal, written: @escaping () -> Void) async -> Bool {
        guard terminals[agent.id] === agent, agent.facts.attentionStatus != "blocked" else { return false }
        select(agent.id)
        for _ in 0..<40 {
            if agent.showsChatView {
                let feed = agent.chatFeed()
                // They stay after what its field holds, kept with the conversation.
                if feed.state != nil, agent.chatTakesWords, feed.add(text) {
                    written()
                    return true
                }
            } else if agent.canType, selectedTerminal === agent {
                return agent.paste(text, written: written)
            }
            try? await Task.sleep(for: .milliseconds(100))
            guard terminals[agent.id] === agent, selected == agent.id else { return false }
        }
        return false
    }
}

/// Words for an agent of the workspace, until it is known which of them.
struct HandedWords: Identifiable {
    let id = UUID()
    let text: String
    /// Runs once the words are in the agent's field.
    var taken: @MainActor () -> Void = {}

    init(_ text: String, taken: @escaping @MainActor () -> Void = {}) {
        self.text = text
        self.taken = taken
    }
}

/// Gives words to the workspace's agent, and brings it to the front. Where
/// several work there it asks which; where none does, the words are copied.
private struct HandsWords: ViewModifier {
    @Binding var words: HandedWords?
    let host: Computer
    let terminal: Terminal
    let say: (String) -> Void
    @Environment(Fleet.self) private var fleet
    @PageStack private var stack
    /// Those the question is about.
    @State private var asked: HandedWords?

    func body(content: Content) -> some View {
        content
            .askBeside(Text("Send to"), item: $asked) { words in
                ForEach(free) { agent in
                    Button {
                        give(words, to: agent)
                    } label: {
                        Text(verbatim: agent.facts.displayName)
                    }
                    .accessibilityIdentifier("send-to-\(agent.id)")
                }
            }
            .onChange(of: words?.id) {
                guard let next = words else { return }
                words = nil
                start(next)
            }
    }

    /// The agents that wait for no answer.
    private var free: [Terminal] {
        host.agents(beside: terminal.id).filter { $0.facts.attentionStatus != "blocked" }
    }

    private func start(_ words: HandedWords) {
        let free = free
        if host.agents(beside: terminal.id).isEmpty {
            UIPasteboard.general.string = words.text
            say(String(localized: "Copied: no agent works in this workspace."))
        } else if free.isEmpty {
            say(String(localized: "Answer the agent first, then send this again."))
        } else if free.count == 1 {
            give(words, to: free[0])
        } else {
            asked = words
        }
    }

    private func give(_ words: HandedWords, to agent: Terminal) {
        stack.close()
        // From another place its own pages go, too: they would cover the words.
        if !fleet.homeTab.holdsWork { fleet.closePages() }
        fleet.panel = nil
        fleet.select(host, agent.id)
        Task {
            if await !host.hand(words.text, to: agent, written: words.taken) {
                UIPasteboard.general.string = words.text
                fleet.notice = String(localized: "The agent didn’t take the text. It is copied: paste it where you need it.")
            }
        }
    }
}

extension View {
    /// Gives `words` to the workspace's agent as soon as there are any, asked
    /// beside this view where several work there. `say` tells what came of it
    /// where nothing opened.
    func handsWords(
        _ words: Binding<HandedWords?>, host: Computer, terminal: Terminal, say: @escaping (String) -> Void
    ) -> some View {
        modifier(HandsWords(words: words, host: host, terminal: terminal, say: say))
    }
}

/// "Send to Agent": the notes or lines gathered in this tab's draft, and the
/// Agents of its workspace to give them to.
struct SendToAgent: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @State private var sending = false

    var body: some View {
        let agents = host.agents(beside: terminal.id)
        Form {
            Section {
                Text(verbatim: terminal.agent.body).font(.footnote.monospaced()).lineLimit(12)
                    .textSelection(.enabled)
            }
            Section {
                if agents.isEmpty {
                    Text("No agent works in this workspace. Open one with + beside the tabs.")
                        .foregroundStyle(Ink.secondary)
                }
                ForEach(agents) { agent in
                    let blocked = agent.facts.attentionStatus == "blocked"
                    Button {
                        give(to: agent)
                    } label: {
                        Label {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(verbatim: agent.facts.displayName)
                                Text(blocked ? "Answer the agent first, then send this again." : "Return stays yours.")
                                    .font(.caption).foregroundStyle(blocked ? Ink.waitingText : Ink.secondary)
                            }
                        } icon: {
                            Image(systemName: "sparkle")
                        }
                    }
                    .disabled(blocked || sending || terminal.agent.body.isEmpty)
                    .accessibilityIdentifier("send-to-\(agent.id)")
                }
            } header: {
                CardTitle("Send to")
            }
            Section {
                Button("Discard", role: .destructive) {
                    terminal.agent.sent()
                    fleet.panel = nil
                }
            }
        }
        .sheetTitle("Send to Agent")
        .presentationDetents([.medium, .large])
    }

    private func give(to agent: Terminal) {
        let text = terminal.agent.body
        guard !text.isEmpty else { return }
        sending = true
        fleet.panel = nil
        let notes = terminal.agent
        Task {
            defer { sending = false }
            let taken = await host.hand(text, to: agent) {
                if notes.body.utf8.elementsEqual(text.utf8) { notes.sent() }
            }
            if !taken {
                fleet.notice = String(localized: "The agent didn’t take the text. It is still in Send to Agent.")
            }
        }
    }
}
