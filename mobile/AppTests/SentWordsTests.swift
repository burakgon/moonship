import Foundation
import MoonshipBridge
import Testing
import UIKit

@testable import Moonship

/// Words sent from the field over a Terminal's keys are this phone's until
/// the computer says that it has them.
@MainActor struct SentWordsTests {
    /// A computer whose Terminal is in front and takes keys.
    private func computer() async throws -> ScriptedComputer {
        let computer = try await ScriptedComputer([:])
        try computer.show()
        return computer
    }

    @Test func wordsOnAConnectionThatBreaksStandInTheFieldAgainAndGoOnlyByHand() async throws {
        let computer = try await computer()
        defer { computer.stop() }
        let terminal = computer.terminal
        terminal.openCompose()
        terminal.draft = "make deploy\n"
        #expect(terminal.sendDraft(enter: true))
        #expect(terminal.draft.isEmpty && !terminal.composing && !terminal.inputRejected)

        computer.host.bridge?.close()
        #expect(terminal.draft == "make deploy\n" && terminal.composing)
        #expect(terminal.inputIssue == .unconfirmed)

        // They may have arrived: the next connection sends nothing by itself.
        try await computer.connect()
        try computer.show()
        #expect(!terminal.sendDraft(enter: true) && terminal.draft == "make deploy\n")
        #expect(computer.typed == ["make deploy\r"])
        terminal.resumeTyping()
        #expect(terminal.sendDraft(enter: true))
        #expect(computer.typed == ["make deploy\r", "make deploy\r"])

        // The computer has them now, and nothing brings them back.
        try await computer.confirm()
        computer.host.bridge?.close()
        #expect(terminal.draft.isEmpty && !terminal.composing && !terminal.inputRejected)
    }

    @Test func onlyWhatTheComputerDoesNotHaveComesBackAndBeforeWhatWasWrittenSince() async throws {
        let computer = try await computer()
        defer { computer.stop() }
        let terminal = computer.terminal
        for words in ["git fetch", "git merge", "git push\n"] {
            terminal.draft = words
            #expect(terminal.sendDraft(enter: true))
        }
        try await computer.confirm()
        terminal.openCompose()
        terminal.draft = "git log"
        computer.host.bridge?.close()
        #expect(terminal.draft == "git merge\ngit push\ngit log" && terminal.composing)
    }

    /// Notes of a review go to an agent as a paste, or through the field.
    @Test func notesStayInTheReviewUntilTheAgentHasThem() async throws {
        let computer = try await computer()
        defer { computer.stop() }
        let terminal = computer.terminal
        // Its program takes several lines as one paste.
        terminal.ingest(.output(Data("\u{1b}[?2004h".utf8)))
        let notes = ReviewBook()
        let patch = try ReviewPatch("@@ -1 +1 @@\n-one\n+two", untracked: false)
        try notes.save(
            ReviewComment(
                source: ReviewSource("a.txt", staged: false, version: nil), range: 2...2, anchor: patch.anchor(2...2),
                quote: "a.txt · Line 1\n\n    +two", text: "Why two?"))
        let given = notes.notes
        let words = ReviewBook.message(given).words
        #expect(await computer.host.hand(words, to: terminal) { notes.handed(given) })
        #expect(computer.typed == ["\u{1b}[200~\(words)\u{1b}[201~"] && notes.notes == given)

        computer.host.bridge?.close()
        #expect(notes.notes == given && terminal.draft == words && terminal.composing)
        #expect(terminal.inputIssue == .unconfirmed)

        try await computer.connect()
        try computer.show()
        terminal.resumeTyping()
        #expect(terminal.sendDraft(enter: true))
        #expect(notes.notes == given)
        try await computer.confirm()
        #expect(notes.notes.isEmpty)
    }

    /// Emptied by hand, the field lets them go: the notes stay in the review.
    @Test func wordsThatCameBackAndAreThrownAwayAreToldToNobody() async throws {
        let computer = try await computer()
        defer { computer.stop() }
        let terminal = computer.terminal
        var told = 0
        #expect(terminal.paste("Say why") { told += 1 })
        #expect(told == 0)
        computer.host.bridge?.close()
        #expect(terminal.draft == "Say why")
        terminal.draft = ""
        try await computer.connect()
        try computer.show()
        terminal.resumeTyping()
        terminal.draft = "ls"
        #expect(terminal.sendDraft(enter: true))
        try await computer.confirm()
        #expect(told == 0)
    }

    /// The system ends the app while they are on their way: they are in the
    /// field again, and the line says that they may have arrived.
    @Test func wordsOnTheirWayOutliveTheAppUntilTheComputerHasThem() async throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        let key = "test-draft-\(UUID().uuidString)"
        defer {
            try? Vault.delete(key)
            try? FileManager.default.removeItem(at: folder)
        }
        let archive = DraftArchive(folder: folder, keyName: key)
        let profile = Profile(
            name: "Office", endpoint: Endpoint(host: "host.invalid", user: "test", fingerprints: ["verified"]),
            installation: Data(repeating: 1, count: 16), keeper: Data(repeating: 2, count: 12))
        let computer = try await ScriptedComputer([:], profile: profile) {
            Terminal(id: 1, host: $0, recovery: DraftWriter(archive: archive))
        }
        defer { computer.stop() }
        try computer.show()
        let terminal = computer.terminal
        let scope = try #require(terminal.draftScope(.command))
        func kept() async throws -> [SavedDraft] { try await archive.recover(scope, excluding: UUID()) }
        func expect(_ texts: [String]) async throws {
            for _ in 0..<100 where try await kept().map(\.text) != texts {
                try await Task.sleep(for: .milliseconds(20))
            }
            #expect(try await kept().map(\.text) == texts)
        }
        terminal.draft = "make deploy"
        #expect(terminal.sendDraft(enter: true))
        terminal.recovery.flush()
        try await expect(["make deploy"])
        // Written since, and not sent.
        terminal.draft = "git log"
        terminal.recovery.flush()
        try await expect(["make deploy\ngit log"])

        let again = Terminal(id: 1, host: computer.host, recovery: DraftWriter(archive: archive))
        again.take(try #require(try await kept().first))
        #expect(again.draft == "make deploy\ngit log" && again.composing && again.inputIssue == .unconfirmed)

        try await computer.confirm()
        terminal.recovery.flush()
        try await expect(["git log"])
        let after = Terminal(id: 1, host: computer.host, recovery: DraftWriter(archive: archive))
        after.take(try #require(try await kept().first))
        #expect(after.draft == "git log" && !after.inputRejected)
    }

    /// A letter of an input method half made in the field stays, with the
    /// words that come back to it meanwhile.
    @Test func wordsThatComeBackLeaveALetterHalfMade() async throws {
        let computer = try await computer()
        defer { computer.stop() }
        let terminal = computer.terminal
        terminal.draft = "make deploy"
        #expect(terminal.sendDraft(enter: true))
        terminal.openCompose()
        let field = ComposeView()
        let hand = ComposeField.Coordinator()
        field.delegate = hand
        field.terminal = terminal
        field.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0))
        field.delegate?.textViewDidChange?(field)
        #expect(terminal.draft == "に")
        computer.host.bridge?.close()
        #expect(terminal.draft == "make deploy\nに")
        field.take(terminal.draft)
        #expect(field.text == "make deploy\nに")
        field.insertText("!")
        #expect(terminal.draft == "make deploy\nに!")
    }
}
