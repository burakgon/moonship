import SwiftUI
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// The head of a chat goes as somebody reads on, and comes back as they go up.
@MainActor @Suite(.serialized) struct ChatHeadTests {
    @Test func itGoesOnceSomebodyReadsOnAndComesBackAsTheyGoUp() {
        var head = ChatHead()
        // A finger that trembles moves nothing.
        for way in [-10.0, 6, -12, 8, -20] as [CGFloat] { head.moved(way, over: 900) }
        #expect(!head.isAway)
        head.moved(-4, over: 900)
        #expect(head.isAway)
        // Nor does it bring it back.
        for way in [10.0, -3, 20, -1, 23] as [CGFloat] { head.moved(way, over: 900) }
        #expect(head.isAway)
        head.moved(1, over: 900)
        #expect(!head.isAway)
        // At once, however far one read on.
        head.moved(-700, over: 900)
        head.moved(24, over: 900)
        #expect(!head.isAway)
        // At the beginning it is there whatever way one went.
        head.moved(-700, over: 900)
        head.comes()
        #expect(!head.isAway)
    }

    @Test func nearTheBeginningItStaysForItWouldComeBackByTheRoomItLeaves() {
        var head = ChatHead()
        head.moved(-60, over: 60)
        #expect(!head.isAway)
        head.moved(-21, over: 81)
        #expect(head.isAway)
        // Once away it is brought back by who goes up, or at the beginning.
        head.moved(-1, over: 40)
        #expect(head.isAway)
    }

    private func list(_ view: UIView?) -> ChatListView? {
        view as? ChatListView ?? view?.subviews.lazy.compactMap { self.list($0) }.first
    }

    private func move(_ list: ChatListView, by points: CGFloat) async throws {
        list.collection.contentOffset.y += points
        try await Task.sleep(for: .milliseconds(80))
    }

    @Test func theListTellsItsPageWhichWayOneGoes() async throws {
        let talk = try await ScriptedChat()
        talk.part = ["from": 1, "more": false]
        let turn: [String: Any] = ["id": "t0", "kind": "turn", "at": 1, "began": 5, "ms": 9000, "end": "done"]
        let words: [[String: Any]] = (2...40).map { k in
            ["id": "s\(k)", "kind": "text", "at": k, "turn": "t0", "text": "Said at \(k).\n\nAnd on."]
        }
        talk.begin(with: [turn] + words)
        talk.feed.opened = ["t0"]
        try await talk.appear()
        let list = try #require(self.list(talk.field?.window))
        try await talk.until { list.shown.count > 1 && list.control.atEnd }
        try await Task.sleep(for: .milliseconds(200))
        #expect(!talk.feed.readsOn)
        try await move(list, by: -600)
        #expect(!talk.feed.readsOn)
        try await move(list, by: 60)
        #expect(talk.feed.readsOn)
        try await move(list, by: -30)
        #expect(!talk.feed.readsOn)
        // Past the end a list springs back: nobody went up.
        try await move(list, by: 100)
        #expect(talk.feed.readsOn)
        let end = list.collection.end
        list.collection.contentOffset.y = end + 80
        try await Task.sleep(for: .milliseconds(80))
        list.collection.contentOffset.y = end
        try await Task.sleep(for: .milliseconds(80))
        #expect(talk.feed.readsOn)
        // What came by itself moves no head either.
        talk.say(#"{"n":3,"set":[{"id":"s41","kind":"text","at":41,"turn":"t0","text":"One more.\n\nAnd on."}]}"#)
        try await Task.sleep(for: .milliseconds(200))
        #expect(talk.feed.readsOn)
        // At its beginning the head is there, also a little way from it.
        list.collection.contentOffset.y = -list.collection.adjustedContentInset.top
        try await Task.sleep(for: .milliseconds(80))
        #expect(!talk.feed.readsOn)
        try await move(list, by: 50)
        #expect(!talk.feed.readsOn)
        // Another list of it, as where a Duo folds, begins with it.
        try await move(list, by: 300)
        #expect(talk.feed.readsOn)
        try await talk.leave()
        try await talk.until { !talk.feed.readsOn }
    }
}
