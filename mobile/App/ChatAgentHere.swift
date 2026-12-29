import MoonshipBridge
import SwiftUI

/// An agent that can go on in this same chat, with all that was said in it (0.54).
struct ChatAgentHere: Equatable, Identifiable {
    /// What its computer knows it by: an agent, or one of its profiles.
    let id: String
    let name: String
    /// It was here before the one there now: its own conversation is taken up.
    let wasHere: Bool
    /// What its plan has left.
    let left: String?
}

/// What is asked before one goes on.
struct ChatHandOver: Equatable {
    let agent: ChatAgentHere
    /// These run beside the one there now, and end with it.
    var ends = [String]()
}

extension ChatFeed {
    /// Those that can go on here, the ones that were here first.
    func agentsHere(on host: Computer, in terminal: Terminal) -> [ChatAgentHere] {
        guard state?.can.contains("agent") == true, within == nil, !over, !isSide else { return [] }
        let had = state?.had ?? []
        let agent = program(on: host, in: terminal)
        let back = had.map { one in
            ChatAgentHere(id: one.agent, name: one.name, wasHere: true, left: ChatCarryWords.left(host.plans[one.agent]))
        }
        let others = (host.agentProfiles ?? []).filter { profile in
            !profile.hidden && profile.agent != agent && host.canChat(profile.agent) && !had.contains { $0.agent == profile.id }
        }
        return back + others.map {
            ChatAgentHere(id: $0.id, name: $0.title, wasHere: false, left: ChatCarryWords.left(host.plans[$0.id]))
        }
    }

    /// One of them was chosen. Where the agent there now has its own Terminal, that closes: the person is asked.
    func chooses(_ agent: ChatAgentHere, in fleet: Fleet, on host: Computer) {
        if state?.follows == true { return handing = ChatHandOver(agent: agent) }
        fleet.goesOn(ChatHandOver(agent: agent), in: self, on: host)
    }
}

extension Fleet {
    /// It goes on: the chat begins anew under it, with all that stands in it. What runs beside the one there is
    /// asked about before it ends.
    func goesOn(_ asked: ChatHandOver, in feed: ChatFeed, on host: Computer) {
        guard feed.acts() else { return }
        feed.problemWithSend = nil
        let before = currentTerminal
        Task {
            do {
                switch try await feed.session.goesOn(with: asked.agent.id, ends: !asked.ends.isEmpty) {
                case .ends(let names): feed.handing = ChatHandOver(agent: asked.agent, ends: names.map { ChatVisible.text($0) })
                case .goes(_, let there):
                    // One that followed its agent's Terminal stands in another now, in the place of that.
                    guard let id = there.flatMap(TerminalID.init(exactly:)), id != feed.terminal else { return }
                    await host.awaitOpened(id, chat: true)
                    if currentTerminal === before || currentTerminal == nil { select(host, id) }
                }
            } catch ChatFailure.refused(let why) {
                feed.problemWithSend = ChatWords.sentences(why)
            } catch {}
        }
    }
}

/// The rows of a menu that lead to them: one alone stands there itself.
struct ChatAgentHereItems: View {
    let host: Computer
    let feed: ChatFeed
    let all: [ChatAgentHere]
    /// Something of it goes on: another begins once that is over.
    let works: Bool
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if !all.isEmpty {
            Menu("Go On Here with", systemImage: "arrow.left.arrow.right") {
                let back = all.filter(\.wasHere)
                ForEach(back) { row($0, "Back to \($0.name)") }
                if !back.isEmpty { Divider() }
                ForEach(all.filter { !$0.wasHere }) { row($0, "\($0.name)") }
            }
            .accessibilityIdentifier("chat-menu-agent-here")
        }
    }

    private func row(_ agent: ChatAgentHere, _ title: LocalizedStringKey) -> some View {
        Button {
            feed.chooses(agent, in: fleet, on: host)
        } label: {
            Text(title)
            if works { Text("Once it has stopped") } else if let left = agent.left { Text(verbatim: left) }
        }
        .disabled(works)
        .accessibilityIdentifier("agent-here-" + agent.id)
    }
}

/// The question before it, where something ends by that.
struct ChatHandOverQuestion: ViewModifier {
    let host: Computer
    let feed: ChatFeed
    @Environment(Fleet.self) private var fleet

    func body(content: Content) -> some View {
        content.alert(
            Text("Go on with \(feed.handing?.agent.name ?? "")?"),
            isPresented: Binding(get: { feed.handing != nil }, set: { if !$0 { feed.handing = nil } }),
            presenting: feed.handing
        ) { asked in
            Button("Go On with \(asked.agent.name)", role: asked.ends.isEmpty ? nil : .destructive) {
                fleet.goesOn(asked, in: feed, on: host)
            }
            Button("Cancel", role: .cancel) {}
        } message: { asked in
            if asked.ends.isEmpty {
                Text("\(feed.agentName)’s Terminal closes. Its conversation stays in Resume.")
            } else {
                Text("This ends with the agent that is here now: \(StartWords.listed(asked.ends)).")
            }
        }
    }
}

extension ChatTime {
    /// "Stopped by Terminal 7 after 2 m": a turn that no person stopped.
    static func stopped(_ ms: Int, by who: ChatStopper, bundle: Bundle = .main) -> String {
        let time = duration(ms, bundle: bundle)
        if let number = who.terminal {
            return time.map { String(localized: "Stopped by Terminal \(String(number)) after \($0)", bundle: bundle) }
                ?? String(localized: "Stopped by Terminal \(String(number))", bundle: bundle)
        }
        if let name = who.name.map({ ChatVisible.text($0) }) {
            return time.map { String(localized: "Stopped by \(name) after \($0)", bundle: bundle) }
                ?? String(localized: "Stopped by \(name)", bundle: bundle)
        }
        return time.map { String(localized: "Stopped by an agent after \($0)", bundle: bundle) }
            ?? String(localized: "Stopped by an agent", bundle: bundle)
    }
}
