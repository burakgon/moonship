import Testing
import UIKit

@testable import Moonship

/// What a tab's menu offers of its Terminal.
@MainActor @Suite struct TerminalMenuTests {
    /// Its bare number, which an agent is told to ask or to read it by; that
    /// it was copied is said where the menu was.
    @Test func theNumberOfATerminalIsCopied() async throws {
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        let board = UIPasteboard.withUniqueName()
        defer { UIPasteboard.remove(withName: board.name) }
        var said = [String]()
        let item = CopyNumberItem(host: computer.host, id: 21) { words, lasts, undo in
            #expect(!lasts && undo == nil)
            said.append(words)
            return {}
        }
        item.copy(to: board)
        #expect(board.string == "21")
        #expect(said == [String(localized: "Copied")])
    }
}
