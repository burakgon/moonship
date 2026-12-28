import SwiftUI
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

@MainActor @Suite struct ChatListTests {
    private final class Heights { var of = [String: CGFloat]() }

    // MARK: Where a conversation stands

    @Test func aFingerThatGoesALittleAndComesBackEndsNothingAndWhoGoesUpDoes() {
        let stand = ChatStand()
        // The end is as far as somebody went up, and as what came meanwhile is high.
        for by in [3.0, -3, 30, -30, 30, -20, 20] { stand.moved(by, end: 400) }
        #expect(stand.follows)
        stand.moved(19, end: 420)
        #expect(!stand.follows)
        // A little back is not its end. The end is.
        stand.moved(-40, end: 380)
        #expect(!stand.follows)
        stand.moved(-340, end: 40)
        #expect(stand.follows)
        // Once there it counts from there.
        stand.moved(5, end: 60)
        #expect(stand.follows)
        stand.moved(5, end: 65)
        #expect(!stand.follows)
    }

    @Test func whoComesBackWithinMinutesIsWhereTheyReadAndLaterAtItsEnd() {
        let stand = ChatStand()
        let now = ContinuousClock.now
        let row = ChatStand.Place(row: "a", y: -15, ends: 40)
        func reads() {
            stand.moved(200, end: 200)
            stand.place = (row: row, within: nil)
        }
        reads()
        stand.leaves(at: now)
        stand.comes(at: now + ChatStand.kept - .milliseconds(1))
        #expect(!stand.follows && stand.place?.row == row)
        // The time counts from when they left it, however long they read.
        stand.leaves(at: now + ChatStand.kept * 3)
        stand.comes(at: now + ChatStand.kept * 4)
        #expect(stand.follows && stand.place == nil)
        // Whoever left it at its end has its end.
        stand.leaves(at: now)
        stand.comes(at: now)
        #expect(stand.follows)
        // The end takes the place away, by a finger or by what one says.
        reads()
        stand.stands(0)
        #expect(stand.follows && stand.place == nil)
    }

    private func json(_ object: Any) -> String {
        String(decoding: (try? JSONSerialization.data(withJSONObject: object)) ?? Data(), as: UTF8.self)
    }

    /// Words of turn "t", a few lines high, each at its number.
    private func words(_ from: Int, _ to: Int) -> [[String: Any]] {
        (from...to).map { k in
            [
                "id": "i\(k)", "kind": "text", "at": k, "turn": "t",
                "text": "What is said at \(k).\n\nIt goes on for a line.\n\nAnd it ends there.",
            ]
        }
    }

    private let began: [String: Any] = ["id": "t", "kind": "turn", "at": 1, "began": 5]

    private func list(_ view: UIView?) -> ChatListView? {
        view as? ChatListView ?? view?.subviews.lazy.compactMap { self.list($0) }.first
    }

    /// A chat in sight that begins with these, once its list has them.
    private func chat(_ items: [[String: Any]]) async throws -> (talk: ScriptedChat, list: ChatListView) {
        let talk = try await ScriptedChat()
        talk.working = true
        talk.begin(with: items)
        try await talk.appear()
        let list = try #require(self.list(talk.field?.window))
        try await talk.until { list.shown.last == "running-t" && self.atEnd(list) }
        return (talk, list)
    }

    private func end(of list: ChatListView) -> CGFloat {
        let view = list.collection
        return view.contentSize.height + view.adjustedContentInset.bottom - view.bounds.height
    }

    private func atEnd(_ list: ChatListView) -> Bool {
        end(of: list) > 100 && abs(end(of: list) - list.collection.contentOffset.y) < 1
    }

    /// Somebody moves the list, up to older rows.
    private func move(_ list: ChatListView, by points: CGFloat) async throws {
        list.collection.contentOffset.y -= points
        try await Task.sleep(for: .milliseconds(100))
    }

    @Test func aPageGoesInOverTheTurnAtWorkAndWhatIsReadStays() async throws {
        let (talk, list) = try await chat([began] + words(961, 1000))
        defer { talk.end() }
        #expect(list.shown == ["more", "running-t"])
        #expect(talk.feed.floor == 961 && talk.asked("page").isEmpty)
        talk.holds = ["page"]
        try await move(list, by: list.collection.contentOffset.y - 300)
        try await talk.until { talk.asked("page").count == 1 }
        #expect(talk.asked("page").first?["before"] as? String == "i961")
        let read = try #require(talk.frame(saying: "What is said at 965."))
        talk.answers["page"] = #""items":\#(json(words(921, 960))),"more":true"#
        talk.reply(to: "page")
        try await talk.until { list.shown.contains("i921") }
        try await Task.sleep(for: .milliseconds(200))
        #expect(list.shown.last == "running-t" && list.shown.count == 42)
        let now = try #require(talk.frame(saying: "What is said at 965."))
        #expect(abs(now.minY - read.minY) < 1, "\(read) \(now)")
        // New words come under it, and what is read stays where it is.
        talk.say(json(["n": 1, "set": words(1001, 1004)]))
        try await talk.until { talk.feed.items.last?.id == "i1004" }
        try await Task.sleep(for: .milliseconds(200))
        #expect(abs((talk.frame(saying: "What is said at 965.")?.minY ?? 0) - read.minY) < 1)
    }

    /// A sub-agent that began long before is counted at once, and has no row; a press on it
    /// brings its page, and the list to it.
    @Test func aSubAgentFromBeforeThePartIsCountedAndAPressBringsItsPage() async throws {
        let agent: [String: Any] = [
            "id": "a", "kind": "step", "at": 100, "turn": "t0", "verb": "agent", "what": "Look", "state": "doing",
        ]
        let now = began.merging(["at": 960]) { $1 }
        let (talk, list) = try await chat([agent, now] + words(961, 1000))
        defer { talk.end() }
        #expect(talk.feed.helpers.map(\.id) == ["a"] && list.shown == ["more", "running-t"])
        let old: [String: Any] = ["id": "t0", "kind": "turn", "at": 99, "began": 1, "ms": 60_000, "end": "done"]
        talk.answers["page"] = #""items":\#(json([old])),"more":false"#
        talk.feed.show(try #require(talk.feed.helpers.first))
        try await talk.until { !talk.feed.stand.follows }
        #expect(talk.asked("page").map { $0["count"] as? Int } == [200])
        #expect(list.shown.first == "turn-t0" && list.collection.contentOffset.y < 200)
    }

    @Test func aTurnThatEndsWhereSomebodyReadsStaysOpenAndElseItFolds() async throws {
        // One that only answered would have no head to fold.
        let step: [String: Any] = [
            "id": "s", "kind": "step", "at": 2, "turn": "t", "verb": "run", "title": "Ran", "what": "make check",
            "state": "done",
        ]
        for reads in [true, false] {
            let (talk, list) = try await chat([began, step] + words(3, 30))
            defer { talk.end() }
            if reads { try await move(list, by: 900) }
            let mark = (3...30).first { n in
                talk.frame(saying: "What is said at \(n).").map { $0.minY > 200 && $0.maxY < 500 } == true
            }
            let read = try #require(mark)
            let place = try #require(talk.frame(saying: "What is said at \(read)."))
            talk.working = false
            talk.say(json(["n": 1, "set": [began.merging(["ms": 9000, "end": "done"]) { $1 }]]))
            try await talk.until { list.shown.contains("turn-t") }
            try await Task.sleep(for: .milliseconds(200))
            #expect(talk.feed.opened.contains("t") == reads)
            guard reads else { continue }
            let now = try #require(talk.frame(saying: "What is said at \(read)."))
            #expect(abs(now.minY - place.minY) < 1, "\(place) \(now)")
        }
    }

    /// So it is with a turn that is one with those before it, and with what followed a message sent into one: all
    /// that holds what is read stands open then.
    @Test func whoReadsInATurnThatIsOneWithOthersStaysThereAsItEnds() async throws {
        func stays(_ items: [[String: Any]], _ turn: [String: Any], open: Set<String>) async throws {
            let (talk, list) = try await chat(items + words(3, 30))
            defer { talk.end() }
            try await move(list, by: 900)
            let mark = (3...30).first { n in
                talk.frame(saying: "What is said at \(n).").map { $0.minY > 200 && $0.maxY < 500 } == true
            }
            let read = try #require(mark)
            let place = try #require(talk.frame(saying: "What is said at \(read)."))
            talk.working = false
            talk.say(json(["n": 1, "set": [turn.merging(["ms": 9000, "end": "done", "keeps": ["i30"]]) { $1 }]]))
            try await talk.until { !list.shown.contains("running-t") }
            try await Task.sleep(for: .milliseconds(200))
            #expect(talk.feed.opened == open)
            let now = try #require(talk.frame(saying: "What is said at \(read)."))
            #expect(abs(now.minY - place.minY) < 1, "\(place) \(now)")
        }
        let joins = began.merging(["joins": "t1"]) { $1 }
        try await stays(
            [
                ["id": "t1", "kind": "turn", "at": 0, "began": 1, "ms": 4000, "end": "done", "keeps": [String]()],
                ["id": "a", "kind": "step", "at": 0.5, "turn": "t1", "verb": "agent", "what": "Look", "state": "done"], joins,
            ], joins, open: ["t"])
        let parts: [[String: Any]] = [["ms": 1000, "steps": 0], ["from": "m", "ms": 8000, "steps": 0]]
        try await stays(
            [began, ["id": "m", "kind": "user", "at": 2, "turn": "t", "text": "And the phone", "state": "sent"]],
            began.merging(["parts": parts]) { $1 }, open: ["t", "went-m"])
    }

    @Test func whoComesBackIsAtTheRowTheyReadAndWhatOneSaysIsSeenToGo() async throws {
        let (talk, list) = try await chat([began] + words(961, 1000))
        defer { talk.end() }
        talk.holds = ["page"]
        try await move(list, by: 1000)
        #expect(!talk.feed.stand.follows)
        let mark = (961...1000).first { n in
            talk.frame(saying: "What is said at \(n).").map { $0.minY > 200 && $0.maxY < 500 } == true
        }
        let read = try #require(mark)
        let place = try #require(talk.frame(saying: "What is said at \(read)."))
        try await talk.leave()
        talk.say(json(["n": 1, "set": words(1001, 1010)]))
        try await talk.until { talk.feed.items.last?.id == "i1010" }
        try await talk.appear()
        try await talk.until { talk.frame(saying: "What is said at \(read).") != nil }
        try await Task.sleep(for: .milliseconds(200))
        let now = try #require(talk.frame(saying: "What is said at \(read)."))
        #expect(abs(now.minY - place.minY) < 1, "\(place) \(now)")
        // Said from there it is seen to go.
        let anew = try #require(self.list(talk.field?.window))
        talk.feed.send("Go on", after: true, chat: talk.chat)
        try await talk.until { self.atEnd(anew) }
        // Left, and come back to after longer than is remembered, it stands at its end.
        try await move(anew, by: 1000)
        try await talk.leave()
        talk.feed.stand.leaves(at: .now - ChatStand.kept)
        try await talk.appear()
        let last = try #require(self.list(talk.field?.window))
        try await talk.until { self.atEnd(last) }
    }

    /// A turn that is opened or folded keeps its line under the finger, also where the end
    /// was followed: that is again only where it is still in sight.
    @Test func whatIsPressedStaysWhereItIsAlsoAtTheEnd() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let done: [String: Any] = ["id": "t", "kind": "turn", "at": 1, "began": 5, "ms": 9000, "end": "done"]
        let last: [String: Any] = ["id": "l", "kind": "turn", "at": 41, "began": 5, "ms": 7000, "end": "done"]
        let work: [[String: Any]] = (42...60).map {
            ["id": "s\($0)", "kind": "text", "at": $0, "turn": "l", "text": "Worked at \($0).\n\nAnd on."]
        }
        let said: [String: Any] = ["id": "e", "kind": "text", "at": 61, "turn": "l", "text": "All of it is done."]
        let step: [String: Any] = [
            "id": "r", "kind": "step", "at": 59.5, "turn": "l", "verb": "run", "title": "Ran", "what": "make",
            "state": "done",
        ]
        talk.begin(with: [done] + words(2, 40) + [last] + work + [step, said])
        talk.feed.opened = ["t"]
        try await talk.appear()
        let list = try #require(self.list(talk.field?.window))
        try await talk.until { list.shown.contains("turn-l") && self.atEnd(list) }
        try await Task.sleep(for: .milliseconds(200))
        #expect(talk.feed.stand.follows)
        let line = try #require(list.places()["turn-l"])
        talk.feed.press("l")
        try await talk.until { talk.reads("Worked at 42.") }
        try await Task.sleep(for: .milliseconds(400))
        #expect(abs((list.places()["turn-l"] ?? 0) - line) < 1 && !talk.feed.stand.follows && !list.control.atEnd)
        // Folded again, the end is where it was, and followed.
        talk.feed.press("l")
        try await talk.until { talk.reads("All of it is done.") && !talk.reads("Worked at 42.") }
        try await Task.sleep(for: .milliseconds(400))
        #expect(abs((list.places()["turn-l"] ?? 0) - line) < 1 && talk.feed.stand.follows && atEnd(list))
    }

    /// The last line of a conversation stands on the field, and what it opens would be under that.
    @Test func whatOpensUnderTheLastLineComesIntoSight() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let done: [String: Any] = ["id": "t", "kind": "turn", "at": 1, "began": 5, "ms": 9000, "end": "done"]
        let last: [String: Any] = ["id": "l", "kind": "turn", "at": 41, "began": 5, "ms": 7000, "end": "stopped"]
        let work: [[String: Any]] = (42...60).map {
            [
                "id": "r\($0)", "kind": "step", "at": $0, "turn": "l", "verb": "run", "title": "Ran",
                "what": "make \($0)", "state": "done",
            ]
        }
        talk.begin(with: [done] + words(2, 40) + [last] + work)
        talk.feed.opened = ["t", ChatFeed.shut + "l"]
        talk.feed.shows = .everything
        try await talk.appear()
        let list = try #require(self.list(talk.field?.window))
        try await talk.until { list.shown.last == "turn-l" && self.atEnd(list) }
        try await Task.sleep(for: .milliseconds(200))
        let line = try #require(list.places()["turn-l"])
        talk.feed.press("l")
        try await talk.until { (list.places()["turn-l"] ?? line) < line - 150 }
        try await talk.until { list.collection.glides == nil }
        #expect(talk.reads("make 42") && !talk.feed.stand.follows && !atEnd(list))
        // Folded again, that line is the end.
        talk.feed.press("l")
        try await talk.until { talk.feed.stand.follows && self.atEnd(list) }
        // Of a little all comes into sight, to the end of the list; of much half a view.
        #expect(ChatListView.goesOn(for: 120, seen: 12, least: 120, room: 540) == 120)
        #expect(ChatListView.goesOn(for: 900, seen: 90, least: 120, room: 540) == 180)
        // Nothing moves where enough of it is, or all, where it folds, or where its line is out
        // of sight.
        for (high, seen) in [(900.0, 130.0), (40, 40), (-300, 12), (900, -400)] {
            #expect(ChatListView.goesOn(for: high, seen: seen, least: 120, room: 540) == 0)
        }
    }

    /// A turn, a fold or another section makes a chat's list anew, and the new one is
    /// there before the old one goes. That is no moment at which nobody looks.
    @Test func aListThatGoesAfterTheNextCameTakesNoPlaceAway() async throws {
        let (talk, list) = try await chat([began] + words(2, 60))
        defer { talk.end() }
        try await move(list, by: 900)
        let (stand, later) = (talk.feed.stand, ContinuousClock.now + ChatStand.kept * 2)
        #expect(!stand.follows && stand.place != nil)
        let next = ChatListView(
            host: talk.host, terminal: talk.terminal, feed: talk.feed, control: ChatListControl(), theme: .dark,
            fleet: talk.fleet
        ) {}
        list.stop()
        stand.comes(next, at: later)
        #expect(!stand.follows && stand.place != nil)
        // The one that is there says when it goes.
        next.stop()
        stand.comes(next, at: later)
        #expect(stand.follows && stand.place == nil)
    }

    /// A finger on the screen, where a list asks what it is on.
    private final class Finger: UITouch {
        var at = CGPoint.zero
        weak var on: UIWindow?
        override var view: UIView? { on?.hitTest(at, with: nil) }
        override func location(in view: UIView?) -> CGPoint { on?.convert(at, to: view) ?? at }
    }

    /// The words of a message that waits open its menu, which the keyboard would
    /// close as it goes. A tap elsewhere puts that away.
    @Test func aTapOnTheWordsOfAMessageThatWaitsIsItsMenusAlone() async throws {
        let (talk, list) = try await chat([began] + words(2, 30))
        defer { talk.end() }
        _ = try await talk.wait("First the ring")
        try await talk.until { talk.frame(saying: "First the ring") != nil && self.atEnd(list) }
        try await Task.sleep(for: .milliseconds(200))
        let (finger, tap) = (Finger(), UITapGestureRecognizer())
        finger.on = list.window
        let (waits, said) = (
            try #require(talk.frame(saying: "First the ring")), try #require(talk.frame(saying: "What is said at 30."))
        )
        finger.at = CGPoint(x: waits.midX, y: waits.midY)
        #expect(!list.gestureRecognizer(tap, shouldReceive: finger))
        finger.at = CGPoint(x: said.midX, y: said.midY)
        #expect(list.gestureRecognizer(tap, shouldReceive: finger))
        finger.at = CGPoint(x: 30, y: waits.midY)
        #expect(list.gestureRecognizer(tap, shouldReceive: finger))
    }

    /// The end that is followed lets go of the list as a held message takes that along,
    /// a few points at a time, and holds it again once it is let go of near the end.
    @Test func aHeldMessageTakesTheListAwayFromItsEnd() async throws {
        let (talk, list) = try await chat([began] + words(2, 60))
        defer { talk.end() }
        let (view, last) = (list.collection, end(of: list))
        func goes(_ by: CGFloat, times: Int) async throws {
            for _ in 0..<times {
                view.contentOffset.y += by
                view.setNeedsLayout()
                view.layoutIfNeeded()
            }
            try await Task.sleep(for: .milliseconds(150))
        }
        view.carried = true
        try await goes(-4, times: 5)
        #expect(abs(view.contentOffset.y - last + 20) < 1 && talk.feed.stand.follows)
        view.carried = false
        try await goes(0, times: 1)
        #expect(atEnd(list))
        view.carried = true
        try await goes(-4, times: 50)
        view.carried = false
        try await goes(0, times: 1)
        #expect(abs(view.contentOffset.y - last + 200) < 1 && !talk.feed.stand.follows)
    }

    /// The keyboard takes room from the list and gives it back: its end stays its
    /// end, and what somebody reads further up stays where it is.
    @Test func theEndAndWhatIsReadStayAsTheKeyboardComesAndGoes() async throws {
        let (talk, list) = try await chat([began] + words(2, 60))
        defer { talk.end() }
        let window = try #require(list.window)
        let (whole, high) = (window.frame.height, list.bounds.height)
        func room(less: CGFloat) async throws {
            window.frame.size.height = whole - less
            try await talk.until { less > 0 ? list.bounds.height < high - 200 : abs(list.bounds.height - high) < 1 }
            try await Task.sleep(for: .milliseconds(200))
        }
        for less in [300.0, 0] {
            try await room(less: less)
            #expect(
                talk.feed.stand.follows && atEnd(list),
                "\(less): \(list.collection.contentOffset.y) of \(end(of: list))")
        }
        try await move(list, by: 900)
        let mark = (2...60).first { n in
            talk.frame(saying: "What is said at \(n).").map { $0.minY > 150 && $0.maxY < 330 } == true
        }
        let read = try #require(mark)
        let place = try #require(talk.frame(saying: "What is said at \(read)."))
        for less in [300.0, 0] {
            try await room(less: less)
            let now = try #require(talk.frame(saying: "What is said at \(read)."))
            #expect(abs(now.minY - place.minY) < 1, "\(less): \(place) \(now)")
            #expect(!talk.feed.stand.follows)
        }
        // Where less than that is left under it, it stands at its end.
        try await room(less: 300)
        list.collection.contentOffset.y = end(of: list) - 100
        try await room(less: 0)
        #expect(atEnd(list), "\(list.collection.contentOffset.y) of \(end(of: list))")
    }

    /// Turned to its side and back, the end is still the end, and where somebody reads
    /// further up they do not land at its top.
    @Test func aListOfAnotherWidthStaysWhereItStands() async throws {
        let (talk, list) = try await chat([began] + words(2, 60))
        defer { talk.end() }
        let window = try #require(list.window)
        let size = window.frame.size
        func turn(_ wide: Bool) async throws {
            window.frame.size = wide ? CGSize(width: size.height, height: size.width) : size
            try await talk.until { (list.bounds.width > list.bounds.height) == wide }
            try await Task.sleep(for: .milliseconds(300))
        }
        for wide in [true, false] {
            try await turn(wide)
            #expect(
                talk.feed.stand.follows && atEnd(list),
                "\(wide): \(list.collection.contentOffset.y) of \(end(of: list))")
        }
        try await move(list, by: 900)
        let above = list.collection.contentOffset.y
        for wide in [true, false] {
            try await turn(wide)
            #expect(!talk.feed.stand.follows && list.collection.contentOffset.y > 300)
        }
        #expect(abs(list.collection.contentOffset.y - above) < 1, "\(list.collection.contentOffset.y), before \(above)")
    }

    /// Fewer rows than the screen holds go along with its foot, and nothing pulls at
    /// them afterwards.
    @Test func fewRowsStayAtTheFootAsTheKeyboardComesAndGoes() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.working = true
        talk.begin(with: [began] + words(2, 3))
        try await talk.appear()
        let list = try #require(self.list(talk.field?.window))
        let window = try #require(list.window)
        let whole = window.frame.height
        try await talk.until { talk.frame(saying: "What is said at 3.") != nil }
        try await Task.sleep(for: .milliseconds(400))
        func under() throws -> CGFloat {
            let said = try #require(talk.frame(saying: "What is said at 3."))
            return list.convert(list.bounds, to: nil).maxY - said.maxY
        }
        let before = try under()
        for less in [300.0, 0] {
            window.frame.size.height = whole - less
            var stood = Set<CGFloat>()
            for _ in 0..<40 {
                try await Task.sleep(for: .milliseconds(10))
                stood.insert(list.collection.contentOffset.y)
            }
            #expect(stood == [0], "\(less)")
            let now = try under()
            #expect(abs(now - before) < 1, "\(less): \(now), before \(before)")
        }
    }

    /// "Chats Show" is chosen while a chat is in sight: its list follows.
    @Test func theListShowsAsMuchOfTheWorkAsIsChosen() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: [
            ["id": "u", "kind": "user", "text": "Fix it", "state": "sent"],
            ["id": "t", "kind": "turn", "began": 0, "ms": 72_000, "end": "done"],
            [
                "id": "s", "kind": "step", "turn": "t", "verb": "run", "title": "Ran", "what": "make check",
                "state": "done",
            ],
            ["id": "w", "kind": "text", "turn": "t", "text": "It is fixed."],
        ])
        talk.feed.shows = .hide
        try await talk.appear()
        try await talk.until { talk.reads("It is fixed.") && !talk.reads("make check") }
        talk.feed.opened.insert("t")
        talk.feed.shows = .everything
        try await talk.until { talk.reads("make check") }
        talk.feed.shows = .messages
        try await talk.until { talk.reads("It is fixed.") && !talk.reads("make check") }
    }

    /// A command that ran unasked says what let it once it is opened, under
    /// what it printed; its line alone does not.
    @Test func aStepThatRanUnaskedSaysWhatLetItOnceOpened() async throws {
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        let host = computer.host
        let terminal = Terminal(id: 5, host: host)
        let feed = terminal.chatFeed()
        let fleet = Fleet(windows: ProfileWindows())
        func height(_ more: [String: Any], open: Bool) throws -> CGFloat {
            let json: [String: Any] = ["id": "r", "kind": "step", "verb": "run", "title": "Ran", "what": "rm -rf x"]
            let item = try #require(ChatItem(json: json.merging(more) { $1 }))
            let row = ChatStep(item: item, open: open, host: host, terminal: terminal, feed: feed) { _ in }
            return UIHostingController(rootView: row.environment(fleet))
                .sizeThatFits(in: CGSize(width: 370, height: 10_000)).height
        }
        let why = ["why": "Allowed without asking, by CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS."]
        #expect(try height(why, open: false) == height([:], open: false))
        for more in [[:], ["out": "gone"], ["diff": "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n"]] {
            #expect(try height(more.merging(why) { $1 }, open: true) > height(more, open: true) + 15, "\(more)")
        }
    }

    /// All rows of the turn at work stand in one cell. In the largest text the
    /// time of a step was drawn over its command there.
    @Test func everyRowOfACellHasItsWholeHeight() async throws {
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        let host = computer.host
        let fleet = Fleet(windows: ProfileWindows())
        let terminal = Terminal(id: 5, host: host)
        let feed = terminal.chatFeed()
        let began = Date().timeIntervalSince1970 * 1000 - 180_000
        func step(_ id: String, _ of: [String: Any]) -> ChatItem {
            ChatItem(json: ["id": id, "kind": "step", "turn": "t", "at": 1].merging(of) { $1 })!
        }
        let steps = [
            step("a", ["verb": "read", "title": "Read", "short": "rows.rs", "state": "done"]),
            step("b", ["verb": "run", "title": "Running", "short": "cargo test", "state": "doing", "began": began]),
            step("c", ["verb": "read", "title": "Read", "short": "list.rs", "state": "done"]),
        ]
        func row(_ item: ChatItem) -> some View {
            ChatStep(item: item, open: false, host: host, terminal: terminal, feed: feed) { _ in }.environment(fleet)
        }
        func height(_ view: some View) -> CGFloat {
            UIHostingController(rootView: view).sizeThatFits(in: CGSize(width: 370, height: 10_000)).height
        }
        let scene = try #require(UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first)
        for type in [DynamicTypeSize.large, .accessibility5] {
            let told = Heights()
            let cell = ChatListColumn {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(steps) { item in
                        row(item).onGeometryChange(for: CGFloat.self) {
                            $0.size.height
                        } action: {
                            told.of[item.id] = $0
                        }
                    }
                }
            }
            .dynamicTypeSize(type)
            let root = UIHostingController(rootView: cell)
            let window = UIWindow(windowScene: scene)
            root.safeAreaRegions = []
            window.rootViewController = root
            window.frame = CGRect(x: 0, y: 0, width: 370, height: height(cell))
            window.isHidden = false
            defer {
                window.isHidden = true
                window.rootViewController = nil
            }
            for _ in 0..<100 where told.of.count < steps.count { try await Task.sleep(for: .milliseconds(20)) }
            for item in steps {
                let whole = height(ChatListColumn { row(item) }.dynamicTypeSize(type))
                let own = try #require(told.of[item.id])
                #expect(abs(own - whole) < 1, "\(item.id) at \(type): \(own) of \(whole)")
            }
        }
    }
}
