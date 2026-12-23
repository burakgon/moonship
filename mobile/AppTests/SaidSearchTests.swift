import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// The tests' own bundle has no table: its words are English.
private final class SaidMarker {}

@MainActor struct SaidSearchTests {
    private let connection = UUID()

    private func question(_ words: String) -> SaidSearch.Question { .init(words, connection: connection) }

    private func said(_ id: String, _ lines: String...) -> SaidConversation {
        SaidConversation(
            conversation: Conversation(
                agent: "claude", id: id, title: id, folder: "/w/orbit", used: 1_797_000_000_000, chat: true,
                running: false, terminal: nil),
            lines: lines.map { SaidMessage(you: true, at: 0, line: $0, spots: []) })
    }

    private func answer(_ found: [SaidConversation] = [], read: Int, of: Int, whole: [String]? = ["Claude Code", "Codex"])
        -> SaidAnswer
    {
        SaidAnswer(found: found, read: read, of: of, agents: whole.map { SearchedAgents(whole: $0) })
    }

    @Test func theComputerLooksOnWhileItHasMoreToReadAndTellsNoneTwice() async {
        let search = SaidSearch()
        var asked = [String]()
        await search.look(for: question("  flaky test "), rest: .zero) { words, from in
            asked.append("\(words) \(from)")
            return switch from {
            case 0: answer([said("a", "one")], read: 2, of: 5)
            // One that moved down as another was used, and one agent whose
            // conversations could not be read this time.
            case 2: answer([said("a", "one"), said("b", "two")], read: 4, of: 5, whole: ["Claude Code"])
            default: answer([said("c", "three")], read: 5, of: 5)
            }
        }
        #expect(asked == ["flaky test 0", "flaky test 2", "flaky test 4"])
        #expect(search.found.map(\.conversation.id) == ["a", "b", "c"])
        #expect(search.agents?.whole == ["Claude Code"])
        #expect(!search.looking && search.refusal == nil && search.read == 5 && search.of == 5)
        // The same words again, as when a page over the sheet goes: they
        // stand. Over another connection it looks anew.
        await search.look(for: question("flaky test"), rest: .zero) { _, _ in answer(read: 9, of: 9) }
        #expect(search.read == 5 && search.found.count == 3)
        await search.look(for: .init("flaky test", connection: UUID()), rest: .zero) { _, _ in answer(read: 9, of: 9) }
        #expect(search.read == 9 && search.found.isEmpty)
        // One letter is not asked for at all.
        await search.look(for: question("a "), rest: .zero) { _, _ in
            Issue.record("one letter is asked")
            return answer(read: 0, of: 0)
        }
        #expect(!search.looking && search.question?.asks == false)
    }

    /// One that had to list its conversations first may have read none of them
    /// by its answer, and one that is busy no further.
    @Test func aComputerThatCameNoFurtherIsAskedOnceMoreBeforeThatIsItsEnd() async {
        let search = SaidSearch()
        func asked(_ words: String, reads: [Int]) async -> [Int] {
            var (reads, asked) = (reads, [Int]())
            await search.look(for: question(words), rest: .zero) { _, from in
                asked.append(from)
                return answer(read: reads.isEmpty ? from : reads.removeFirst(), of: 5)
            }
            return asked
        }
        let slow = await asked("slow", reads: [0, 2, 2, 5])
        #expect(slow == [0, 0, 2, 2] && search.short == nil && search.read == 5)
        let stuck = await asked("stuck", reads: [])
        #expect(stuck == [0, 0] && search.short ?? (9, 9) == (0, 5) && !search.looking)
        let further = await asked("further on", reads: [2])
        #expect(further == [0, 2, 2] && search.short ?? (9, 9) == (2, 5))
        // One that found as many as are shown ends for that.
        await search.look(for: question("many"), rest: .zero) { _, _ in
            answer((0..<200).map { said("\($0)", "x") }, read: 3, of: 5)
        }
        #expect(search.found.count == 200 && search.short == nil)
    }

    @Test func anAnswerToWordsNoLongerTypedIsNeverShown() async {
        let search = SaidSearch()
        let (begun, began) = AsyncStream.makeStream(of: Void.self)
        let (gate, open) = AsyncStream.makeStream(of: Void.self)
        let first = Task {
            await search.look(for: question("socket"), rest: .zero) { _, _ in
                began.yield()
                for await _ in gate { break }
                return answer([said("late", "the socket")], read: 1, of: 1)
            }
        }
        for await _ in begun { break }
        #expect(search.looking)
        first.cancel()
        await search.look(for: question("sockets"), rest: .zero) { _, _ in answer([said("now", "sockets")], read: 1, of: 1) }
        open.yield()
        await first.value
        #expect(search.question?.words == "sockets" && search.found.map(\.conversation.id) == ["now"] && !search.looking)
        // Nor its failure; and what was found for other words goes at once.
        let failing = Task {
            await search.look(for: question("gone"), rest: .zero) { _, _ in
                began.yield()
                try? await Task.sleep(for: .seconds(30))
                throw BridgeFailure.disconnected
            }
        }
        for await _ in begun { break }
        #expect(search.found.isEmpty && search.looking)
        failing.cancel()
        await failing.value
        #expect(search.refusal == nil)
    }

    /// As while the connection is looked after: the list stands, and the
    /// computer cannot be asked for what is typed meanwhile.
    @Test func whatWasFoundForOtherWordsIsNotToldOfThoseTypedSince() async {
        let search = SaidSearch()
        await search.look(for: question("socket"), rest: .zero) { _, _ in answer([said("a", "x")], read: 1, of: 1) }
        #expect(search.about(" socket ").found.count == 1)
        let since = search.about("sockets")
        #expect(since.found.isEmpty && since.question?.words == "sockets" && since.looking && !since.slow)
        // Nor that nothing was found, or why it was not looked for.
        await search.look(for: question("gone"), rest: .zero) { _, _ in answer(read: 1, of: 1) }
        #expect(!search.about("gone").looking && search.about("gone too").looking)
        await search.look(for: question("full"), rest: .zero) { _, _ in throw BridgeFailure.disconnected }
        #expect(search.about("full").refusal != nil && search.about("fuller").refusal == nil)
        // One letter is not looked for.
        #expect(!search.about("s").looking && search.about("s").question?.asks == false)
        #expect(!SaidSearch().about("").looking)
    }

    @Test func aComputerThatCannotLookSaysWhyAndIsAskedAgain() async {
        let search = SaidSearch()
        await search.look(for: question("flaky"), rest: .zero) { _, _ in
            throw BridgeFailure.remote("Unknown Projects command.")
        }
        #expect(search.refusal == .older && !search.looking)
        await search.look(for: question("flaky"), rest: .zero) { _, _ in throw BridgeFailure.remote("Its disk is full.") }
        #expect(search.refusal == .said("Its disk is full."))
        await search.look(for: question("flaky"), rest: .zero) { _, _ in answer([said("a", "x")], read: 1, of: 1) }
        #expect(search.refusal == nil && search.found.count == 1)
    }

    @Test func whatWasSearchedIsSaidWithWhatWasNot() throws {
        let english = Bundle(for: SaidMarker.self)
        let turkish = try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init(path:)))
        let whole = ["Claude Code", "Codex", "Pi", "OpenCode", "Antigravity"]
        let all = SearchedAgents(whole: whole, chats: ["Gemini CLI"])
        #expect(SaidCopy.searched(all, on: "studio", bundle: english) == [
            "Searched: Claude Code, Codex, Pi, OpenCode, Antigravity, and the chats you had here in the last 30 days.",
            "What was said to Gemini CLI in a Terminal is not searched.",
        ])
        #expect(SaidCopy.searched(all, on: "studio", bundle: turkish) == [
            "Arananlar: Claude Code, Codex, Pi, OpenCode, Antigravity ve son 30 günde burada yaptığınız sohbetler.",
            "Gemini CLI ile bir Terminal’de konuşulanlar aranmaz.",
        ])
        #expect(SaidCopy.leftOut(all, on: "studio").isEmpty)
        // Without sqlite3 there; and of a computer with an earlier Moonship.
        let lacks = SearchedAgents(whole: ["Claude Code"], needs: [.init(agent: "OpenCode", program: "sqlite3")])
        #expect(SaidCopy.searched(lacks, on: "studio", bundle: english) == [
            "Searched: Claude Code, and the chats you had here in the last 30 days.",
            "OpenCode’s conversations need sqlite3 on studio.",
        ])
        #expect(
            SaidCopy.leftOut(lacks, on: "studio", bundle: turkish)
                == ["OpenCode konuşmaları için studio üzerinde sqlite3 gerekli."])
        #expect(
            SaidCopy.searched(nil, on: "studio", bundle: english)
                == ["Update Moonship on studio to search Pi and OpenCode there too."])
        // One that ended early: nobody knows whose it had come to.
        #expect(SaidCopy.searched(all, short: (40, 90), on: "studio", bundle: english) == [
            "Searched 40 of 90 conversations on studio.",
            "What was said to Gemini CLI in a Terminal is not searched.",
        ])
        #expect(
            SaidCopy.leftOut(lacks, short: (0, 90), on: "studio", bundle: turkish)
                == ["studio üzerinde 0 / 90 konuşma arandı.", "OpenCode konuşmaları için studio üzerinde sqlite3 gerekli."])
        #expect(
            SaidCopy.refused(.older, on: "studio", bundle: english)
                == "Update Moonship on studio to find what was said in its conversations.")
        #expect(
            SaidCopy.refused(.older, on: "studio", bundle: turkish)
                == "Konuşmalarında söylenenleri bulmak için studio üzerindeki Moonship’i güncelleyin.")
        #expect(SaidCopy.refused(.said("Its disk is full."), on: "studio") == "Its disk is full.")
    }

    @Test func theWordsLookedForAreUnderlinedAndInSight() throws {
        func line(_ text: String, _ words: String...) -> SaidMessage {
            SaidMessage(you: true, at: 0, line: text, spots: words.compactMap { text.range(of: $0) })
        }
        func marked(_ line: SaidMessage) -> [String] {
            let shown = line.shown()
            return shown.runs.filter { $0.underlineStyle != nil }.map { String(shown[$0.range].characters) }
        }
        func whole(_ line: SaidMessage) -> String { String(line.shown().characters) }
        let short = line("İstanbul’daki flaky testi düzelt", "testi", "flaky")
        #expect(whole(short) == short.line && marked(short) == ["flaky", "testi"])
        // Far along its line: from a whole word a little before it on.
        let far = line("Once the pictures are done and everybody has seen them, look at the flaky test", "flaky", "test")
        #expect(whole(far) == "…seen them, look at the flaky test" && marked(far) == ["flaky", "test"])
        // With no word to begin at, and none told.
        let dense = line(String(repeating: "東京", count: 30) + "flaky", "flaky")
        #expect(whole(dense) == "…" + String(repeating: "東京", count: 12) + "flaky")
        #expect(whole(line("Nothing marked in it")) == "Nothing marked in it" && marked(line("Nothing marked")).isEmpty)
    }

    @Test func aChatKnownFromWhatWasKeptOfItIsOfferedNoTerminal() {
        func talk(journal: Bool) -> Conversation {
            Conversation(
                agent: "gemini", id: "a", title: "a", folder: "/w", used: 1, chat: true, running: false, terminal: nil,
                journal: journal)
        }
        #expect(ResumePress.offersTerminal(talk(journal: false)) && !ResumePress.offersTerminal(talk(journal: true)))
        #expect(ResumePress(talk(journal: true)) == .resume(chat: true))
    }
}
