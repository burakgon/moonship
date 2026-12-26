import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// The line "New", as the window has it (`left_off.rs`).
@MainActor @Suite struct ChatLeftOffTests {
    private func item(_ id: String, _ kind: String, _ at: Int, _ more: [String: Any]) -> ChatItem {
        ChatItem(json: ["id": id, "kind": kind, "at": at].merging(more) { $1 })!
    }

    private func said(_ id: String, _ at: Int, _ text: String, turn: String? = "t") -> ChatItem {
        item(id, "text", at, ["text": text].merging(turn.map { ["turn": $0] } ?? [:]) { $1 })
    }

    private func read(_ id: String, _ at: Int) -> ChatItem {
        item(id, "step", at, ["turn": "t", "verb": "read", "title": "Read", "what": "\(id).rs", "state": "done"])
    }

    private var first: [ChatItem] {
        [
            item("u", "user", 1, ["text": "Mend it", "state": "sent"]), item("t", "turn", 2, ["began": 0]),
            said("a", 3, "I look."), read("s", 4),
        ]
    }

    /// The rows by what they say, with the line after `place`.
    private func rows(_ items: [ChatItem], _ place: ChatLeftOff.Place?, opened: Set<String> = []) -> [String] {
        var rows = ChatFeed.rows(items, state: nil, opened: opened)
        if let at = place?.over(rows, items) { rows.insert(.new(at: rows[at].at), at: at) }
        return rows.compactMap { row in
            switch row {
            case .new: "New"
            case .turn: "turn"
            case .steps(_, let folded, let shown, _): "\(folded.count + shown.count) steps"
            case .foot: nil
            case .user(let item), .text(let item, _): item.text
            default: row.id
            }
        }
    }

    @Test func aLineStandsOverWhatWasSaidWhileNobodyLooked() throws {
        let left = try #require(ChatLeftOff.Place.last(in: first))
        // A step more is no news.
        var items = first + [read("s2", 5)]
        #expect(left.seen(in: items) == nil)
        items.append(said("b", 6, "Found it."))
        let after = try #require(left.seen(in: items))
        #expect(rows(items, after) == ["Mend it", "turn", "I look.", "New", "2 steps", "Found it."])
        // The turn ends, and what was seen folds into its line: it is over that. Opened, it
        // is where it was.
        items[1] = item("t", "turn", 2, ["began": 0, "ms": 60_000, "end": "done"])
        #expect(rows(items, after) == ["Mend it", "New", "turn", "Found it."])
        #expect(rows(items, after, opened: ["t"]) == ["Mend it", "turn", "I look.", "New", "2 steps", "Found it."])
        // What the person wrote elsewhere is not new to them, nor is what stands before it.
        items.append(item("u2", "user", 7, ["text": "Thanks", "state": "sent"]))
        #expect(left.seen(in: items) == nil)
        items.append(said("c", 8, "Gladly.", turn: nil))
        #expect(rows(items, left.seen(in: items)).suffix(3) == ["Thanks", "New", "Gladly."])
        // What an agent wrote there is.
        items.append(item("u3", "user", 9, ["text": "Look again", "state": "sent", "by": "Codex"]))
        let gladly = try #require(ChatLeftOff.Place.last(in: Array(items.dropLast())))
        #expect(rows(items, gladly.seen(in: items)).suffix(3) == ["Gladly.", "New", "Look again"])
    }

    /// A message that waited as they looked away goes by itself, after the answer that came
    /// meanwhile: that is new all the same, also once another goes while the line stands.
    @Test func aMessageThatWaitedAndWentHidesNothingThatWasSaid() {
        func later(_ id: String, _ at: Int, _ more: [String: Any] = [:]) -> ChatItem {
            item(id, "user", at, ["text": "Then this", "state": "sent"].merging(more) { $1 })
        }
        let begun = first + [later("w1", 5, ["state": "waiting"]), later("w2", 6, ["unread": true])]
        var line = ChatLeftOff()
        line.comes()
        line.told(begun, ready: true)
        line.leaves(begun, sleeps: false)
        line.comes()
        let items = first + [said("b", 7, "Mended."), later("w1", 8)]
        line.told(items + [later("w2", 9, ["unread": true])], ready: true)
        #expect(line.after?.id == "a")
        #expect(rows(items, line.after) == ["Mend it", "turn", "I look.", "New", "1 steps", "Mended.", "Then this"])
        line.told(items + [later("w2", 10)], ready: true)
        #expect(line.after?.id == "a")
        // One they wrote elsewhere since says that they have read it.
        line.told(items + [later("w2", 10), later("u3", 11)], ready: true)
        #expect(line.after == nil)
    }

    /// One that streams on, and a program that counts its items anew.
    @Test func wordsThatWentOnAreNewAndAPlaceIsFoundByWhatWasSaidThere() throws {
        let left = try #require(ChatLeftOff.Place.last(in: first))
        var items = first
        items[2] = said("a", 3, "I look. It is")
        #expect(rows(items, left.seen(in: items)).prefix(4) == ["Mend it", "turn", "New", "I look. It is"])

        let anew = [
            item("2-u", "user", 1, ["text": "Mend it", "state": "sent"]), item("2-t", "turn", 2, ["began": 0]),
            said("2-a", 3, "I look.", turn: "2-t"),
        ]
        let more = [said("2-b", 6, "Found it.", turn: "2-t"), said("2-c", 7, "Mended.", turn: "2-t")]
        // Only its last items at first: the place is not among them yet.
        let after = try #require(left.seen(in: more))
        #expect(rows(more, after) == ["Found it.", "Mended."])
        #expect(rows(anew + more, after) == ["Mend it", "turn", "I look.", "New", "Found it.", "Mended."])
    }

    @Test func itStaysAsTheyLookAwayAgainAndGoesAsTheyWrite() {
        var line = ChatLeftOff()
        let now = ContinuousClock.now
        line.comes()
        line.told(first, ready: true, at: now)
        #expect(line.after == nil)
        // A page lies over the chat, and nothing comes: nothing is new then.
        line.leaves(first, sleeps: false)
        line.comes()
        line.told(first, ready: true, at: now)
        let more = first + [said("b", 6, "Found it.")]
        line.told(more, ready: true, at: now)
        #expect(line.after == nil)
        // The app is away: what came is known once the chat is told anew, however late.
        line.leaves(more, sleeps: true)
        line.comes()
        line.told(more, ready: true, at: now)
        line.told(more, ready: false, at: now + .seconds(9))
        let further = more + [said("c", 7, "Mended.")]
        line.told(further, ready: true, at: now + .seconds(12))
        #expect(line.after?.id == "b")
        // It stays where nothing more is said, and goes with what they write elsewhere.
        line.leaves(further, sleeps: false)
        line.comes()
        line.told(further, ready: true, at: now + .seconds(20))
        #expect(line.after?.id == "b")
        line.told(further + [item("u2", "user", 8, ["text": "Thanks", "by": "Terminal"])], ready: true, at: now)
        #expect(line.after == nil)
        // Nothing came within the moment that is waited for: what comes then is seen.
        line.leaves(further, sleeps: true)
        line.comes()
        for after in [0, 1] { line.told(further, ready: true, at: now + .seconds(after)) }
        line.told(further + [said("d", 9, "Done.")], ready: true, at: now + .seconds(4))
        #expect(line.after == nil)
    }

    @Test func theWayToTheEndSaysThatSomethingNewWasSaidThere() {
        let stand = ChatStand()
        stand.heard(first)
        stand.stands(.infinity)
        // A step is no words, nor is a message that waits or an older page.
        stand.heard([said("z", 0, "Long ago")] + first + [read("s2", 5)])
        stand.heard(first + [item("w", "user", 9, ["text": "Later", "state": "waiting"])])
        #expect(!stand.unseen)
        // The same words are, once there are more of them.
        var items = first
        items[2] = said("a", 3, "I look. It is")
        stand.heard(items)
        #expect(stand.unseen)
        stand.stands(0)
        #expect(!stand.unseen)
        // What was seen at the end is not new once that is left again.
        stand.heard(items + [said("b", 6, "Found it.")])
        stand.stands(.infinity)
        stand.heard(items + [said("b", 6, "Found it."), read("s3", 7)])
        #expect(!stand.unseen)
        stand.heard(items + [said("b", 6, "Found it."), said("c", 8, "Mended.")])
        #expect(stand.unseen)
    }
}
