import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// A key pasted into the first message of new work. None here is one: a row of letters goes round.
@Suite struct StartKeysTests {
    private let key = "npm_" + String(String(repeating: "aB3dEF5gH7jK9mN1pQ2rS4tU6vW8xY0zA", count: 2).prefix(36))

    @Test func itsPlaceStandsInTheWordsAndNotTheKey() throws {
        let first = try #require(ChatPastedKeys.placed("Publish it with \(key)", over: "Publish it with ", held: [:], plain: []))
        #expect(first.words == "Publish it with ⟦NPM_TOKEN⟧" && first.name == "NPM_TOKEN" && first.value == key)
        // Another beside it has a name of its own, the same one keeps its own, and one that is to stand there as it is does.
        let held = ["NPM_TOKEN": key], other = String(key.dropLast()) + "Z"
        #expect(ChatPastedKeys.placed("⟦NPM_TOKEN⟧ \(other)", over: "⟦NPM_TOKEN⟧ ", held: held, plain: [])?.name == "NPM_TOKEN_2")
        #expect(ChatPastedKeys.placed("With \(key)", over: "With ", held: held, plain: [])?.name == "NPM_TOKEN")
        #expect(ChatPastedKeys.placed("With \(key)", over: "With ", held: [:], plain: [key]) == nil)
        // One that is gone from here is pasted again at its place.
        let again = try #require(ChatPastedKeys.placed("⟦NPM_TOKEN⟧ \(key)", over: "⟦NPM_TOKEN⟧ ", held: [:], plain: []))
        #expect(again.words == "⟦NPM_TOKEN⟧ " && again.name == "NPM_TOKEN")
        // Written letter for letter, and words that are no key.
        #expect(ChatPastedKeys.placed("Wit", over: "Wi", held: [:], plain: []) == nil)
        #expect(ChatPastedKeys.placed("With some more words", over: "With ", held: [:], plain: []) == nil)
    }

    @Test func itsComputerIsAskedWithThoseTheWordsName() throws {
        let words = "Publish with ⟦A⟧ and ⟦A⟧, not ⟦C⟧", token = String(repeating: "0a", count: 16)
        let keys = try #require(StartKeys(words, held: ["A": "one/two", "B": "three"], token: token))
        #expect(try keys.asks == ["start-keys", token, #"{"secrets":[{"name":"A","value":"one/two"}]}"#])
        #expect(keys.handed(words) == "Publish with ⟦A:\(token)⟧ and ⟦A:\(token)⟧, not ⟦C⟧")
        #expect(StartKeys("No place", held: ["A": "one"]) == nil && StartKeys("⟦C⟧", held: ["A": "one"]) == nil)
        let own = try #require(StartKeys(words, held: ["A": "one"]))
        #expect(own.token.wholeMatch(of: /[0-9a-f]{32}/) != nil)
    }
}
