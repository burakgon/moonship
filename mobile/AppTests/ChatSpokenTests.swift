import Foundation
import Testing

@testable import Moonship

/// What is said of a chat in front to who does not see it.
@Suite struct ChatSpokenTests {
    private typealias Stand = ChatSpoken.Stand

    @Test func eachIsSaidOnceAndACardGoesFirst() throws {
        let english = try #require(Bundle.main.path(forResource: "en", ofType: "lproj").flatMap(Bundle.init(path:)))
        let quiet = Stand(turn: "t1", end: "done", answer: "Old."), works = Stand(works: true, turn: "t1", end: "done")
        #expect(works.says(since: quiet, bundle: english) == "Working" && works.says(since: works, bundle: english) == nil && quiet.says(since: quiet, bundle: english) == nil)
        let asks = Stand(works: true, asks: "q1", asked: "Which one?", turn: "t1", end: "done")
        #expect(asks.says(since: works, bundle: english) == "Asks you: Which one?" && asks.says(since: asks, bundle: english) == nil)
        // Answered: it goes on, which is nothing new to say.
        #expect(works.says(since: asks, bundle: english) == nil)
        #expect(Stand(turn: "t2", end: "done", answer: "It is mended.").says(since: works, bundle: english) == "Finished. It is mended.")
        #expect(Stand(turn: "t2", end: "done").says(since: works, bundle: english) == "Finished")
        #expect(Stand(turn: "t2", end: "failed").says(since: works, bundle: english) == "Failed")
        #expect(Stand(turn: "t2", end: "stopped").says(since: works, bundle: english) == "Stopped")
        // A turn that ended while the next is at work already.
        #expect(Stand(works: true, turn: "t2", end: "done").says(since: works, bundle: english) == nil)
    }
}
