import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

@MainActor @Suite struct ConversationTabTests {
    /// A tab where one agent asks another shows all the two said, in order,
    /// and nothing of another tab. The computer names only the newest.
    @Test func aTabOfTwoAgentsShowsAllTheySaid() async throws {
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        computer.said = [
            .init(id: "a", terminal: 2, question: "Which way?", answer: "The **left** one."),
            .init(id: "b", terminal: 3, question: "Elsewhere?", answer: "No."),
            .init(id: "c", terminal: 2, question: "And then?", state: .running, byPerson: true),
        ]
        let talk = AskedTalk()
        #expect(!talk.known && talk.exchanges.isEmpty)
        await talk.read(computer.host, Terminal(id: 2, host: computer.host))
        #expect(computer.read == ["c"])
        #expect(talk.known && talk.problem == nil)
        #expect(talk.exchanges.map(\.turn.question) == ["Which way?", "And then?"])
        #expect(talk.exchanges.map(\.turn.isUser) == [false, true])
        #expect(talk.exchanges.map(\.answer) == [ChatMarkdown.blocks("The **left** one."), []])
        // The answer comes, and is read; one with nothing said knows that too.
        computer.said[2].state = .answered
        computer.said[2].answer = "Straight on."
        await talk.read(computer.host, Terminal(id: 2, host: computer.host))
        #expect(talk.exchanges.map(\.turn.answer) == ["The **left** one.", "Straight on."])
        let none = AskedTalk()
        await none.read(computer.host, Terminal(id: 9, host: computer.host))
        #expect(none.known && none.exchanges.isEmpty)
    }

    /// What the person wrote is in sight as soon as it went, and once.
    @Test func whatOneSaysIsInSightAtOnce() async throws {
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        let terminal = Terminal(id: 2, host: computer.host)
        computer.said = [.init(id: "a", terminal: 2, question: "Paint it", answer: "Which color?", state: .needsInput)]
        let talk = AskedTalk()
        await talk.read(computer.host, terminal)
        computer.said[0].state = .clarified
        computer.said.append(.init(id: "b", terminal: 2, question: "Blue", state: .running, byPerson: true))
        let later = AskedTalk()
        await later.read(computer.host, terminal)
        let blue = try #require(later.exchanges.last?.turn)
        talk.sent(blue)
        talk.sent(blue)
        #expect(talk.exchanges.map(\.id) == ["a", "b"])
        await talk.read(computer.host, terminal)
        #expect(talk.exchanges == later.exchanges)
    }

    /// It opens as a conversation, and its switch leads to the Terminal and
    /// back, also while the computer is away.
    @Test func itsSwitchLeadsToTheTerminalAndBack() async throws {
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        let (host, terminal, fleet) = (computer.host, computer.terminal, Fleet(windows: ProfileWindows()))
        var facts = Facts(id: 1)
        facts.conversation = true
        host.facts[1] = facts
        host.layout.inboxRevision = 1
        host.select(1)
        #expect(terminal.showingChat && terminal.reads)
        let there = try #require(FormSwitch(host: host, terminal: terminal))
        #expect(there.form == .terminal && there.enabled(host))
        there.press(host, terminal, fleet: fleet)
        #expect(!terminal.showingChat && !terminal.reads)
        host.state = .suspended
        let back = try #require(FormSwitch(host: host, terminal: terminal))
        #expect(back.form == .chat && back.enabled(host))
        back.press(host, terminal, fleet: fleet)
        #expect(terminal.showingChat)
    }
}
