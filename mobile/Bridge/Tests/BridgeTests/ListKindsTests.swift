import Foundation
import Testing

@testable import MoonshipBridge

/// The bell's request names every kind the phone shows (0.31), and a Core
/// before 0.31, which refuses the longer words, is asked again without them.
@Suite struct TheBellNamesItsKinds {
    @Test func theListAndReadAllNameEveryKindAndCanGoWithout() {
        #expect(ListKinds.notifications() == ["notifications", "kinds", "done,asks,failed,checks,tasks,limit,renewed,resets"])
        #expect(ListKinds.notifications(most: 50) == ["notifications", "50", "kinds", ListKinds.known])
        #expect(ListKinds.notifications(named: false) == ["notifications"])
        #expect(ListKinds.readAll() == ["read", "all", "kinds", ListKinds.known])
        #expect(ListKinds.readAll(named: false) == ["read", "all"])
        // Every kind the phone draws is named, and nothing else.
        let named = Set(ListKinds.known.split(separator: ",").map(String.init))
        #expect(named == Set(["done", "asks", "failed", "checks", "tasks", "limit", "renewed", "resets"]))
        #expect(named.allSatisfy { ListNotice.Kind(rawValue: $0) != nil })
    }

    @Test func anOlderCoresRefusalIsToldFromAnyOther() {
        #expect(ListKinds.refusesKinds("moonship list rows | done ID | …"))
        #expect(ListKinds.refusesKinds("  moonship list rows"))
        #expect(!ListKinds.refusesKinds("The computer did not answer. Try again."))
        #expect(!ListKinds.refusesKinds(""))
    }

    @Test func theTwoNewKindsAreReadWithTheListsOwnUnread() throws {
        let text = #"{"unread":3,"revision":9,"notifications":[{"number":2,"kind":"renewed","title":"Claude Code · second can work again","body":"Its week renewed.","read":false},{"number":1,"kind":"resets","title":"A banked reset of Codex ends today at 18:24","body":"3 banked. Use it or it is gone.","read":false},{"number":0,"kind":"someday","title":"x","read":true}]}"#
        let list = try #require(ListNotices.reading(text))
        #expect(list.unread == 3 && list.notifications.map(\.kind) == [.renewed, .resets, nil])
    }
}
