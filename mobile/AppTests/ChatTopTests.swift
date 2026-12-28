import SwiftUI
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// A message sent from here goes to the top, and its answer is read from its beginning.
@MainActor @Suite(.serialized) struct ChatTopTests {
    // MARK: The rules

    @Test func aMessageLiesUnderTheEdgeAndALongOneOverItAsFarAsItsAnswerNeeds() {
        // Its bubble is as far down as the first of a chat.
        #expect(ChatTop.y(high: 80, room: 600) == ChatListLayout.top - ChatFeed.Row.over)
        #expect(ChatTop.y(high: 306, room: 600) == ChatListLayout.top - ChatFeed.Row.over)
        #expect(ChatTop.y(high: 500, room: 600) == -200)
        // The way is quick at first, and never longer than half a second.
        #expect(ChatRise.time(0, of: 600) == 0.2 && abs(ChatRise.time(5000, of: 600) - 0.48) < 0.001)
        #expect(ChatRise.part(0) == 0 && ChatRise.part(1) == 1 && ChatRise.part(0.3) > 0.7)
    }

    private func item(_ id: String, _ kind: String, _ at: Int, _ more: [String: Any] = [:]) throws -> ChatItem {
        try #require(ChatItem(json: ["id": id, "kind": kind, "at": at].merging(more) { $1 }))
    }

    @Test func itsAnswerIsTheTurnThatBeginsWithItOrTheOneItWasSaidInto() throws {
        let said = try item("u", "user", 1), old = try item("t0", "turn", 0, ["end": "done"])
        let turn = try item("t", "turn", 2), ended = try item("t", "turn", 2, ["end": "done"])
        #expect(ChatTop.answer(to: "u", in: [old]) == nil)
        #expect(ChatTop.answer(to: "u", in: [old, said]) == ChatTop.Answer.none)
        #expect(ChatTop.answer(to: "u", in: [old, said, turn]) == .written)
        #expect(ChatTop.answer(to: "u", in: [old, said, ended]) == .over)
        let failed = try item("u", "user", 1, ["state": "failed"])
        #expect(ChatTop.answer(to: "u", in: [failed]) == .over)
        // Said into a turn, that is what answers it.
        let into = try item("u", "user", 3, ["turn": "t"])
        #expect(ChatTop.answer(to: "u", in: [turn, into]) == .written)
        #expect(ChatTop.answer(to: "u", in: [ended, into]) == .over)
        // One that the agent has not read as that ended begins the next, but where that was stopped.
        let unread = try item("u", "user", 3, ["turn": "t", "unread": true]), next = try item("t1", "turn", 4)
        #expect(ChatTop.answer(to: "u", in: [ended, unread]) == ChatTop.Answer.none)
        #expect(ChatTop.answer(to: "u", in: [ended, unread, next]) == .written)
        let stopped = try item("t", "turn", 2, ["end": "stopped"])
        #expect(ChatTop.answer(to: "u", in: [stopped, unread]) == .over)
    }

    @Test func whileItIsAnsweredTheEndIsFollowedByAPressAlone() throws {
        let stand = ChatStand()
        func hears(_ items: ChatItem...) { stand.heard(items) }
        stand.sends("k")
        #expect(stand.follows && stand.sent == "k")
        stand.rises("u")
        #expect(!stand.follows && stand.sticks && stand.sent == nil)
        let (said, turn) = (try item("u", "user", 1), try item("t", "turn", 2))
        hears(said, turn)
        // Who goes down to its end by hand reads on where they are.
        stand.moved(-40, end: 0)
        #expect(!stand.follows && !stand.sticks)
        stand.goesToEnd()
        #expect(stand.follows)
        // With it over, the end is what it always was.
        stand.sends("k")
        stand.rises("u")
        hears(said, try item("t", "turn", 2, ["end": "done"]))
        #expect(stand.top?.answer == .over)
        stand.settles(300)
        #expect(!stand.follows && stand.top?.answer == .past)
        stand.moved(-300, end: 0)
        #expect(stand.follows)
        // Who moved the list before the message had its row is taken nowhere.
        stand.sends("k")
        stand.moved(100, end: 100)
        #expect(stand.sent == nil && !stand.follows)
        // Taken back, or in a conversation begun anew, there is none, and who was at it has the end.
        stand.sends("k")
        stand.rises("u")
        hears(turn)
        #expect(stand.top == nil && stand.follows)
        // After as long as is remembered it is forgotten.
        stand.sends("k")
        stand.rises("u")
        stand.place = (row: .init(row: "u", y: -6, ends: 40), within: nil)
        stand.leaves(at: .now - ChatStand.kept)
        stand.comes()
        #expect(stand.top == nil && stand.follows)
    }

    // MARK: In the list

    private func json(_ object: Any) -> String {
        String(decoding: (try? JSONSerialization.data(withJSONObject: object)) ?? Data(), as: UTF8.self)
    }

    private func list(_ view: UIView?) -> ChatListView? {
        view as? ChatListView ?? view?.subviews.lazy.compactMap { self.list($0) }.first
    }

    private func words(_ from: Int, _ to: Int, turn: String, _ name: String = "Said") -> [[String: Any]] {
        (from...to).map { k in
            [
                "id": "\(name)\(k)", "kind": "text", "at": k, "turn": turn,
                "text": "\(name) at \(k).\n\nIt goes on for a line.\n\nAnd it ends there.",
            ]
        }
    }

    private let old: [String: Any] = ["id": "t0", "kind": "turn", "at": 1, "began": 5, "ms": 9000, "end": "done"]
    private func turn(_ more: [String: Any] = [:]) -> [String: Any] {
        ["id": "t", "kind": "turn", "at": 1000, "began": 50].merging(more) { $1 }
    }

    /// A chat in sight at its end, with enough in it to fill the screen.
    private func chat(_ items: [[String: Any]]? = nil) async throws -> (talk: ScriptedChat, list: ChatListView) {
        let talk = try await ScriptedChat()
        talk.part = ["from": 1, "more": false]
        talk.begin(with: items ?? [old] + words(2, 40, turn: "t0"))
        talk.feed.opened = ["t0"]
        try await talk.appear()
        let list = try #require(self.list(talk.field?.window))
        try await talk.until { list.shown.count > 1 && list.control.atEnd }
        try await Task.sleep(for: .milliseconds(200))
        return (talk, list)
    }

    /// Where the row of an item begins on the list, once that stands still.
    private func y(_ id: String, in list: ChatListView) -> CGFloat? {
        list.places()[id].map { $0 - list.convert(CGPoint.zero, to: nil).y }
    }

    private func end(of list: ChatListView) -> CGFloat {
        max(0, list.collection.contentSize.height - list.collection.bounds.height)
    }

    /// Says it from the field, and waits until it stands at the top.
    private func says(_ words: String, _ talk: ScriptedChat, _ list: ChatListView) async throws -> String {
        talk.feed.send(words, after: false, chat: talk.chat)
        try await talk.until { talk.feed.items.last?.text == words }
        let id = try #require(talk.feed.items.last?.id)
        try await talk.until { talk.feed.stand.top?.row == id }
        try await Task.sleep(for: .milliseconds(700))
        return id
    }

    @Test func whatOneSaysGoesToTheTopAndItsAnswerIsReadFromItsBeginning() async throws {
        let (talk, list) = try await chat()
        defer { talk.end() }
        let id = try await says("What is new here?", talk, list)
        let top = ChatListLayout.top - ChatFeed.Row.over
        #expect(abs(try #require(y(id, in: list)) - top) < 1)
        // All that is under it is room: nothing is to be gone to.
        #expect(list.control.atEnd && abs(end(of: list) - list.collection.contentOffset.y) < 1)
        // Its answer is written into that, and beyond the foot, and nothing moves.
        talk.working = true
        for k in stride(from: 1001, through: 1021, by: 5) {
            talk.say(json(["n": 1, "set": [turn()] + words(k, k + 4, turn: "t", "New")]))
            try await talk.until { talk.feed.items.last?.id == "New\(k + 4)" }
            try await Task.sleep(for: .milliseconds(150))
            #expect(abs(try #require(y(id, in: list)) - top) < 1, "\(k)")
        }
        #expect(!talk.feed.stand.follows && !list.control.atEnd && list.control.unseen)
        // Down there by hand it is read on from there: what comes is under it.
        list.collection.contentOffset.y = end(of: list)
        try await Task.sleep(for: .milliseconds(100))
        #expect(!talk.feed.stand.follows)
        let was = list.collection.contentOffset.y
        talk.say(json(["n": 1, "set": words(1026, 1030, turn: "t", "New")]))
        try await talk.until { end(of: list) > was + 100 }
        try await Task.sleep(for: .milliseconds(100))
        #expect(abs(list.collection.contentOffset.y - was) < 1)
        // A press goes to the end and follows it.
        list.control.toEnd?(false)
        #expect(talk.feed.stand.follows)
        talk.say(json(["n": 1, "set": words(1031, 1035, turn: "t", "New")]))
        try await talk.until { talk.feed.items.last?.id == "New1035" }
        try await Task.sleep(for: .milliseconds(200))
        #expect(abs(list.collection.contentOffset.y - end(of: list)) < 1 && list.control.atEnd)
    }

    /// The first of a conversation, too, and with the few rows of one at the foot before it.
    @Test func itGoesUpFromWhereItWasDrawnAlsoInAShortConversation() async throws {
        let (talk, list) = try await chat([old] + words(2, 3, turn: "t0"))
        defer { talk.end() }
        let before = try #require(y("Said3", in: list))
        let way = Way(list.collection) { talk.feed.stand.top.flatMap { self.y($0.row, in: list) } }
        defer { way.ends() }
        talk.feed.send("And now?", after: false, chat: talk.chat)
        try await talk.until { talk.feed.stand.top != nil }
        try await Task.sleep(for: .milliseconds(700))
        // From where it was drawn at the foot up, with no way back.
        let seen = way.seen
        #expect(try #require(seen.first) > before - 60 && seen.count > 5, "\(before) \(seen)")
        #expect(zip(seen, seen.dropFirst()).allSatisfy { $0 > $1 - 0.5 }, "\(seen)")
        let id = try #require(talk.feed.stand.top?.row)
        #expect(abs(try #require(y(id, in: list)) - ChatListLayout.top + ChatFeed.Row.over) < 1)
    }

    @Test func whoIsReadingAsItsTurnEndsReadsOnWhereTheyAre() async throws {
        let (talk, list) = try await chat()
        defer { talk.end() }
        let id = try await says("What is new here?", talk, list)
        talk.working = true
        let step: [String: Any] = [
            "id": "s", "kind": "step", "at": 1003, "turn": "t", "verb": "run", "title": "Ran", "what": "make", "state": "done",
        ]
        let last: [String: Any] = [
            "id": "last", "kind": "text", "at": 1004, "turn": "t",
            "text": (1...30).map { "The answer at \($0)." }.joined(separator: "\n\n"),
        ]
        // Its answer begins in the upper half of any screen.
        talk.say(json(["n": 1, "set": [turn()] + words(1001, 1001, turn: "t", "New") + [step, last]]))
        try await talk.until { talk.reads("The answer at 1.") }
        try await Task.sleep(for: .milliseconds(200))
        let read = try #require(talk.frame(saying: "The answer at 1."))
        talk.working = false
        talk.say(json(["n": 1, "set": [turn(["ms": 9000, "end": "done"])]]))
        try await talk.until { list.shown.last == "last" || list.shown.contains("turn-t") }
        try await Task.sleep(for: .milliseconds(300))
        #expect(!talk.reads("New at 1001."))
        let now = try #require(talk.frame(saying: "The answer at 1."))
        #expect(abs(now.minY - read.minY) < 1, "\(read) \(now)")
        // What was between is folded, and what was asked came down by that.
        #expect(try #require(y(id, in: list)) > 20)
        #expect(!talk.feed.stand.follows && talk.feed.stand.top?.answer == .past)
        // Now the end is followed once it is reached.
        list.collection.contentOffset.y = end(of: list)
        try await Task.sleep(for: .milliseconds(100))
        #expect(talk.feed.stand.follows)
    }

    @Test func theRoomGoesOnceNoneOfItIsInSight() async throws {
        let (talk, list) = try await chat()
        defer { talk.end() }
        let id = try await says("What is new here?", talk, list)
        let short: [String: Any] = ["id": "a", "kind": "text", "at": 1002, "turn": "t", "text": "Nothing."]
        talk.say(json(["n": 1, "set": [turn(["ms": 900, "end": "done"]), short]]))
        try await talk.until { talk.reads("Nothing.") }
        try await Task.sleep(for: .milliseconds(200))
        let place = try #require(y(id, in: list))
        // The room is under the answer still, and its end is followed.
        #expect(talk.feed.stand.top != nil && talk.feed.stand.follows && list.control.atEnd)
        #expect(abs(place - ChatListLayout.top + ChatFeed.Row.over) < 1)
        // Up until none is in sight, it is no more there to come down to.
        let last = try #require(talk.frame(saying: "Nothing."))
        list.collection.contentOffset.y -= list.convert(CGPoint(x: 0, y: list.bounds.maxY), to: nil).y - last.maxY + 40
        try await talk.until { talk.feed.stand.top == nil }
        list.layoutIfNeeded()
        let rest = end(of: list) - list.collection.contentOffset.y
        #expect(rest > 0 && rest < 100, "\(rest)")
    }

    @Test func oneThatWaitsStaysAtTheEnd() async throws {
        let (talk, list) = try await chat()
        defer { talk.end() }
        talk.working = true
        talk.say(json(["n": 1, "set": [turn()] + words(1001, 1003, turn: "t", "New")]))
        try await talk.until { list.shown.last?.hasPrefix("running-") == true && list.control.atEnd }
        talk.feed.send("Later", after: true, chat: talk.chat)
        try await talk.until { talk.feed.queued.count == 1 && list.shown.last == "queue" }
        try await Task.sleep(for: .milliseconds(300))
        #expect(talk.feed.stand.top == nil && talk.feed.stand.sent == nil && talk.feed.stand.follows)
        #expect(abs(list.collection.contentOffset.y - end(of: list)) < 1)
        // Its turn comes, and the end goes on being followed.
        talk.working = false
        talk.next()
        try await talk.until { list.shown.last != "queue" }
        try await Task.sleep(for: .milliseconds(200))
        #expect(talk.feed.stand.top == nil && talk.feed.stand.follows)
    }

    /// Said into the turn at work it is answered there, under all that this did before.
    @Test func oneSaidIntoTheTurnAtWorkGoesToTheTopThere() async throws {
        let (talk, list) = try await chat()
        defer { talk.end() }
        talk.say(json(["n": 1, "set": [turn()] + words(1001, 1009, turn: "t", "New")]))
        try await talk.until { list.shown.last?.hasPrefix("running-") == true && list.control.atEnd }
        talk.holds = ["send"]
        talk.feed.send("Look at the tests, too", after: false, chat: talk.chat)
        try await talk.until { talk.asked("send").count == 1 }
        let key = try #require(talk.asked("send").last?["key"] as? String)
        let said: [String: Any] = [
            "id": "u", "kind": "user", "at": 1010, "turn": "t", "text": "Look at the tests, too", "key": key,
        ]
        talk.say(json(["n": 1, "set": [said]]))
        talk.reply(to: "send")
        try await talk.until { talk.feed.stand.top?.row == "u" }
        try await Task.sleep(for: .milliseconds(700))
        let edge = list.convert(CGPoint.zero, to: nil).y
        func stands(_ place: SourceLocation = #_sourceLocation) throws -> CGFloat {
            try #require(talk.frame(saying: "Look at the tests, too"), sourceLocation: place).minY - edge
        }
        let top = try stands()
        #expect(top > 0 && top < 60, "\(top)")
        talk.say(json(["n": 1, "set": words(1011, 1030, turn: "t", "New")]))
        try await talk.until { talk.feed.items.last?.id == "New1030" }
        try await Task.sleep(for: .milliseconds(200))
        #expect(abs(try stands() - top) < 1 && !list.control.atEnd)
        // As that turn ends it folds, and what was said stands where it was, by itself now.
        talk.say(json(["n": 1, "set": [turn(["ms": 9000, "end": "done"])]]))
        try await talk.until { list.shown.last?.hasPrefix("running-") != true }
        try await Task.sleep(for: .milliseconds(300))
        let now = try stands()
        #expect(abs(now - top) < 1, "\(now) \(top)")
    }

    @Test func itStaysAtTheTopAsTheKeyboardGoesAndOlderRowsComeOverIt() async throws {
        let (talk, list) = try await chat()
        defer { talk.end() }
        let window = try #require(list.window)
        let whole = window.frame.height
        window.frame.size.height = whole - 300
        try await talk.until { list.bounds.height < whole - 300 }
        let id = try await says("What is new here?", talk, list)
        let top = ChatListLayout.top - ChatFeed.Row.over
        #expect(abs(try #require(y(id, in: list)) - top) < 1)
        window.frame.size.height = whole
        try await Task.sleep(for: .milliseconds(400))
        #expect(abs(try #require(y(id, in: list)) - top) < 1 && list.control.atEnd)
        window.frame.size.height = whole - 300
        try await Task.sleep(for: .milliseconds(400))
        #expect(abs(try #require(y(id, in: list)) - top) < 1)
        // A turn over it opens or folds: it goes along.
        talk.feed.opened = []
        try await Task.sleep(for: .milliseconds(400))
        #expect(abs(try #require(y(id, in: list)) - top) < 1)
    }

    @Test func aLongOneIsOverTheEdgeSoThatItsAnswerBeginsInSight() async throws {
        let (talk, list) = try await chat()
        defer { talk.end() }
        let long = (1...60).map { "Line \($0) of what is asked." }.joined(separator: "\n")
        talk.feed.send(long, after: false, chat: talk.chat)
        try await talk.until { talk.feed.stand.top != nil }
        try await Task.sleep(for: .milliseconds(700))
        let id = try #require(talk.feed.stand.top?.row)
        let first: [String: Any] = ["id": "a", "kind": "text", "at": 1002, "turn": "t", "text": "It begins here."]
        talk.say(json(["n": 1, "set": [turn(), first]]))
        try await talk.until { talk.reads("It begins here.") }
        try await Task.sleep(for: .milliseconds(200))
        let answer = try #require(talk.frame(saying: "It begins here.")).minY - list.convert(CGPoint.zero, to: nil).y
        #expect(try #require(y(id, in: list)) <= ChatListLayout.top)
        #expect(answer > 0 && answer < list.bounds.height * 0.75, "\(answer) of \(list.bounds.height)")
    }

    /// Back within minutes, it stands as it was left, and where another list shows it.
    @Test func whoComesBackHasItAtTheTopStill() async throws {
        let (talk, list) = try await chat()
        defer { talk.end() }
        let id = try await says("What is new here?", talk, list)
        talk.working = true
        talk.say(json(["n": 1, "set": [turn()] + words(1001, 1020, turn: "t", "New")]))
        try await talk.until { talk.feed.items.last?.id == "New1020" }
        try await talk.leave()
        try await talk.appear()
        let anew = try #require(self.list(talk.field?.window))
        try await talk.until { y(id, in: anew) != nil }
        try await Task.sleep(for: .milliseconds(200))
        #expect(abs(try #require(y(id, in: anew)) - ChatListLayout.top + ChatFeed.Row.over) < 1)
        #expect(!talk.feed.stand.follows)
        try await talk.leave()
        talk.feed.stand.leaves(at: .now - ChatStand.kept)
        try await talk.appear()
        let last = try #require(self.list(talk.field?.window))
        try await talk.until { last.control.atEnd && abs(last.collection.contentOffset.y - end(of: last)) < 1 }
        #expect(talk.feed.stand.top == nil && talk.feed.stand.follows)
    }

    // MARK: Where a chat opens

    /// Opens a chat with these in it, at their last message where that is chosen.
    private func opens(
        _ items: [[String: Any]], chosen: Bool = true, part: [String: Any]? = ["from": 1, "more": false],
        _ made: (ScriptedChat) async throws -> Void = { _ in }
    ) async throws -> (talk: ScriptedChat, list: ChatListView) {
        UserDefaults.standard.set(chosen ? "message" : nil, forKey: ChatOpens.key)
        let talk = try await ScriptedChat()
        talk.part = part
        talk.begin(with: items)
        try await made(talk)
        try await talk.appear()
        let list = try #require(self.list(talk.field?.window))
        try await talk.until { list.shown.count > 1 && !talk.feed.stand.opens }
        try await Task.sleep(for: .milliseconds(200))
        return (talk, list)
    }

    private func user(_ id: String, _ at: Int, _ more: [String: Any] = [:]) -> [String: Any] {
        ["id": id, "kind": "user", "at": at, "text": "Asked in \(id)"].merging(more) { $1 }
    }
    private func done(_ id: String, _ at: Int) -> [String: Any] {
        ["id": id, "kind": "turn", "at": at, "began": 5, "ms": 9000, "end": "done"]
    }
    private func answer(_ id: String, _ at: Int, _ turn: String, lines: Int) -> [String: Any] {
        [
            "id": id, "kind": "text", "at": at, "turn": turn,
            "text": (1...lines).map { "Line \($0) of \(id)." }.joined(separator: "\n\n"),
        ]
    }
    private var talked: [[String: Any]] {
        [user("u1", 1), done("t1", 2), answer("a1", 3, "t1", lines: 30), user("u2", 4), done("t2", 5)]
    }

    @Test func aChatOpensAtTheLastMessageOfItsPersonWhereTheyChoseThat() async throws {
        defer { UserDefaults.standard.removeObject(forKey: ChatOpens.key) }
        let items = talked + [answer("a2", 6, "t2", lines: 60)]
        let top = ChatListLayout.top - ChatFeed.Row.over
        // Without the choice at its end.
        var (talk, list) = try await opens(items, chosen: false)
        #expect(talk.feed.stand.follows && abs(list.collection.contentOffset.y - end(of: list)) < 1)
        talk.end()
        (talk, list) = try await opens(items)
        #expect(abs(try #require(y("u2", in: list)) - top) < 1)
        #expect(!talk.feed.stand.follows && !list.control.atEnd)
        // Within minutes one is where one read.
        list.collection.contentOffset.y -= 300
        try await Task.sleep(for: .milliseconds(100))
        try await talk.leave()
        try await talk.appear()
        list = try #require(self.list(talk.field?.window))
        try await talk.until { y("u2", in: list) != nil }
        try await Task.sleep(for: .milliseconds(200))
        #expect(abs(try #require(y("u2", in: list)) - top - 300) < 1)
        // And later at the message again.
        try await talk.leave()
        talk.feed.stand.leaves(at: .now - ChatStand.kept)
        try await talk.appear()
        list = try #require(self.list(talk.field?.window))
        try await talk.until { y("u2", in: list).map { abs($0 - top) < 1 } == true }
        talk.end()
        // A short answer has room under it, and a turn that is at work goes on there.
        (talk, list) = try await opens(talked + [answer("a2", 6, "t2", lines: 1)])
        #expect(abs(try #require(y("u2", in: list)) - top) < 1 && list.control.atEnd && talk.feed.stand.follows)
        talk.end()
        // It is the very last there is.
        (talk, list) = try await opens(Array(talked.prefix(3)) + [user("u3", 7)])
        #expect(abs(try #require(y("u3", in: list)) - top) < 1)
        talk.end()
    }

    @Test func itOpensAtItsEndWhereSomethingIsAskedOrNoneIsTheirs() async throws {
        defer { UserDefaults.standard.removeObject(forKey: ChatOpens.key) }
        let items = talked + [answer("a2", 6, "t2", lines: 60)]
        var (talk, list) = try await opens(items) { talk in
            try await talk.reach()
            _ = try await talk.ask([
                "id": "q", "ask": "permission", "title": "Run make", "choices": [["id": "yes", "title": "Allow"]],
            ])
        }
        #expect(talk.feed.stand.follows && abs(list.collection.contentOffset.y - end(of: list)) < 1)
        talk.end()
        // What a scheduled task or another agent wrote is none of theirs.
        let task = user("u3", 7, ["task": ["id": "k", "name": "Nightly"], "by": "Nightly"])
        (talk, list) = try await opens(items + [task, done("t3", 8), answer("a3", 9, "t3", lines: 3)])
        #expect(abs(try #require(y("u2", in: list)) - ChatListLayout.top + ChatFeed.Row.over) < 1)
        talk.end()
        (talk, list) = try await opens([done("t1", 2), answer("a1", 3, "t1", lines: 60)])
        #expect(talk.feed.stand.follows && abs(list.collection.contentOffset.y - end(of: list)) < 1)
        talk.end()
    }

    @Test func oneFromBeforeThePartThatIsHereIsBrought() async throws {
        defer { UserDefaults.standard.removeObject(forKey: ChatOpens.key) }
        let running: [String: Any] = ["id": "t", "kind": "turn", "at": 960, "began": 5]
        let (talk, list) = try await opens([running] + words(961, 1000, turn: "t", "New"), part: nil) { talk in
            talk.hello = ["find": true]
            talk.answers["find"] = #""found":[{"id":"u","kind":"user","at":959,"line":"Asked in u"}]"#
            let before = [user("u", 959)] + words(950, 958, turn: "t0", "Old")
            talk.answers["page"] = #""items":\#(json(before)),"more":false"#
            talk.begin(with: [running] + words(961, 1000, turn: "t", "New"))
        }
        defer { talk.end() }
        #expect(talk.asked("find").first?["of"] as? String == "user" && !talk.asked("page").isEmpty)
        #expect(abs(try #require(y("u", in: list)) - ChatListLayout.top + ChatFeed.Row.over) < 1)
        #expect(!talk.feed.stand.follows)
    }
}

/// Each place that something had as a list moved.
@MainActor private final class Way: NSObject {
    private(set) var seen = [CGFloat]()
    private let list: UIScrollView
    private let place: () -> CGFloat?

    init(_ list: UIScrollView, _ place: @escaping () -> CGFloat?) {
        (self.list, self.place) = (list, place)
        super.init()
        list.addObserver(self, forKeyPath: #keyPath(UIScrollView.contentOffset), context: nil)
    }

    func ends() { list.removeObserver(self, forKeyPath: #keyPath(UIScrollView.contentOffset)) }

    override nonisolated func observeValue(
        forKeyPath: String?, of: Any?, change: [NSKeyValueChangeKey: Any]?, context: UnsafeMutableRawPointer?
    ) {
        MainActor.assumeIsolated {
            if let now = place(), now != seen.last { seen.append(now) }
        }
    }
}
