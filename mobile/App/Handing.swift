import MoonshipBridge
import SwiftUI

/// Words on their way from a review or a file to an Agent's prompt. Its tab
/// comes to the front and they go in as a paste. Return stays the person's:
/// they read what they send, and a question is never answered by accident.
extension Computer {
    /// The Agents that work in the workspace of `id`, the one in front first.
    func agents(beside id: TerminalID) -> [Terminal] {
        let here = projects.row(for: id)?.terminals ?? [id]
        let preferred = projects.row(for: id).flatMap(projects.preferred(in:))
        let agents = here.compactMap { terminals[$0] }
            .filter { !$0.facts.status.isEmpty && $0.facts.exitStatus == nil && !$0.facts.conversation }
        return agents.filter { $0.id == preferred } + agents.filter { $0.id != preferred }
    }

    /// Bring the Agent to the front and put the words in its prompt once its
    /// screen is there. Nothing is sent when the Agent waits for an answer.
    /// `written` runs once the bytes went to the program, after a review of
    /// the lines where its prompt would take each line as Return.
    func hand(_ text: String, to agent: Terminal, written: @escaping () -> Void) async -> Bool {
        guard terminals[agent.id] === agent, agent.facts.attentionStatus != "blocked" else { return false }
        select(agent.id)
        for _ in 0..<40 {
            if agent.canType, selectedTerminal === agent {
                if agent.paste(text, source: .terminal) {
                    written()
                    return true
                }
                guard let review = agent.pasteReview, review.text == text else { return false }
                review.written = written
                return true
            }
            try? await Task.sleep(for: .milliseconds(100))
            guard terminals[agent.id] === agent, selected == agent.id else { return false }
        }
        return false
    }
}

/// "Send to agent": the notes or lines gathered in this tab's draft, and the
/// Agents of its workspace to give them to.
struct SendToAgent: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var sending = false
    @State private var problem: LocalizedStringKey?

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
                        .foregroundStyle(theme.muted)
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
                                    .font(.caption).foregroundStyle(blocked ? StatusInk.waiting.color : theme.muted)
                            }
                        } icon: {
                            Image(systemName: "sparkle")
                        }
                    }
                    .disabled(blocked || sending || terminal.agent.body.isEmpty)
                    .accessibilityIdentifier("send-to-\(agent.id)")
                }
            } header: {
                Text("Send to")
            }
            if let problem { Text(problem).foregroundStyle(StatusInk.error.color) }
            Section {
                Button("Discard", role: .destructive) {
                    terminal.agent.sent()
                    fleet.panel = nil
                }
            }
        }
        .sheetTitle("Send to agent")
        .presentationDetents([.medium, .large])
    }

    private func give(to agent: Terminal) {
        let text = terminal.agent.body
        guard !text.isEmpty else { return }
        sending = true
        problem = nil
        fleet.panel = nil
        let notes = terminal.agent
        Task {
            defer { sending = false }
            let taken = await host.hand(text, to: agent) {
                if notes.body.utf8.elementsEqual(text.utf8) { notes.sent() }
            }
            if !taken {
                fleet.notice = String(localized: "The agent didn’t take the text. It is still in Send to agent.")
            }
        }
    }
}
