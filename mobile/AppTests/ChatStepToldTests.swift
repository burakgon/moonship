import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What a step says that its computer counted for it.
@MainActor @Suite struct ChatStepToldTests {
    private func step(_ more: [String: Any]) throws -> ChatItem {
        try #require(ChatItem(json: ["id": "s1", "kind": "step", "verb": "run", "state": "done"].merging(more) { $1 }))
    }

    @Test func aSearchSaysWhatItFoundAndThatItStopped() throws {
        let all = try step(["found": ["files": 4, "hits": 17], "ms": 900])
        #expect(ChatStep.end(all) == String(localized: "\(17) found"))
        #expect(
            ChatStep.end(try step(["found": ["files": 4, "hits": 17, "more": true]]))
                == String(localized: "\(17)+ found"))
        #expect(ChatStep.end(try step(["found": ["files": 4, "more": true]])) == String(localized: "\(4)+ files"))
        // One that went wrong says that.
        #expect(ChatStep.end(try step(["state": "failed", "found": ["files": 4]])) == String(localized: "failed"))
        #expect(ChatFoundCount(try step([:])) == nil)
    }

    @Test func aChangeOfTheListAndOfTheMemoryAreSaid() throws {
        let list = try step([
            "verb": "tool",
            "list": [
                "done": 3, "of": 7, "more": 2,
                "changed": [["how": "done", "text": "Write the parser"], ["how": "later", "text": "Rest"]],
            ],
        ])
        #expect(ChatStep.end(list) == "3/7")
        #expect(ChatListChange(list)?.changed == [String(localized: "Done: \("Write the parser")"), "Rest"])
        #expect(
            try step(["memory": ["line": "Write in English."]]).remembered
                == String(localized: "Remembered: \("Write in English.")"))
        #expect(try step(["memory": [String: Any]()]).remembered == String(localized: "Memory changed"))
        #expect(try step([:]).remembered == nil)
    }
}
