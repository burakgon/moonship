import Foundation
import MoonshipBridge
import Testing
import UIKit

@testable import Moonship

/// The pictures of a conversation: which there are, where they stand, and how they come.
@MainActor @Suite struct ChatPicturesTests {
    private func item(_ json: [String: Any]) -> ChatItem { ChatItem(json: json)! }
    private func looked(_ id: String, turn: String = "t1", _ sizes: [(Int, Int)], more: [String: Any] = [:]) -> ChatItem {
        item([
            "id": id, "kind": "step", "at": 3, "turn": turn, "verb": "read", "title": "Read", "what": "shots/\(id).png", "state": "done",
            "pictures": sizes.map { ["type": "image/png", "bytes": 1000, "w": $0.0, "h": $0.1] },
        ].merging(more) { $1 })
    }
    private func picture(_ n: Int = 0, _ width: Double = 400, _ height: Double = 300, bytes: Int = 1000) -> ChatPicture {
        ChatPicture(item: "s\(n)", n: 0, name: "shot.png", size: CGSize(width: width, height: height), bytes: bytes)
    }

    @Test func anItemTellsOfThePicturesThatCanBeShown() {
        let step = looked("home", [(1206, 2622), (10, 0), (640, 480)])
        #expect(ChatPicture.of(step).map(\.n) == [0, 2])
        #expect(ChatPicture.of(step).map(\.name) == ["home.png", "home.png"])
        let sent = item([
            "id": "u", "kind": "user", "at": 1, "text": "", "files": [
                ["name": "red.png", "type": "image/png", "bytes": 10, "w": 8, "h": 8], ["name": "notes.txt", "type": "text/plain", "bytes": 3],
            ],
        ])
        #expect(ChatPicture.of(sent).map(\.name) == ["red.png"])
        #expect(ChatSentFile.of(sent).map(\.name) == ["notes.txt"])
        // What has no file's name is called as the step is.
        #expect(ChatPicture.of(looked("x", [(8, 8)], more: ["what": ""])).map(\.name) == [ChatWords.local("Read")])
    }

    @Test func aFileIsNamedAsWhatItIs() {
        #expect(ChatPicture.file("home.png", type: "image/png") == "home.png")
        #expect(ChatPicture.file("home.JPEG", type: "image/jpeg") == "home.JPEG")
        #expect(ChatPicture.file("home.png", type: "image/webp") == "home.png.webp")
        #expect(ChatPicture.file("../..", type: "image/gif") == "-...gif")
        #expect(ChatPicture.file("", type: "image/png") == "picture.png")
    }

    /// As the computer's window has them (`tiles` in app/talk/feed.rs).
    @Test func asManyStandInALineAsHaveRoom() {
        let tall = (0..<9).map { picture($0, 1206, 2622) }
        let line = ChatTiles(tall, room: 329, folded: false)
        #expect(line.shown.map(\.size) == Array(repeating: CGSize(width: 55, height: 120), count: 4))
        #expect((line.more, line.next?.item) == (5, "s4"))
        #expect(line.height == 120)
        // All that go in stand there without a number.
        #expect(ChatTiles(Array(tall.prefix(5)), room: 329, folded: false).more == 0)
        // Of what is folded the last ones, in their order.
        let small = ChatTiles(tall, room: 329, folded: true)
        #expect(small.shown.map(\.picture.item) == ["s4", "s5", "s6", "s7", "s8"])
        #expect((small.more, small.height) == (4, 56))
        // A wide one leaves room for how many more there are.
        let wide = ChatTiles([picture(0, 3000, 400), picture(1)], room: 200, folded: false)
        #expect(wide.shown.map(\.size.width) == [128])
        #expect(wide.more == 1)
        // One is told as one, there as under the messages that wait.
        #expect([1, 2].map { ChatTiles.said($0).key } == ["1 more picture", "%lld more pictures"])
        #expect([1, 2].map { ChatQueue.more($0).key } == ["1 more waits · Show All", "%lld more wait · Show All"])
        // A small one is as large as it is, but never too small to press.
        #expect(ChatTiles([picture(0, 60, 20)], room: 329, folded: false).shown[0].size == CGSize(width: 60, height: 28))
        #expect(ChatTiles([picture(0, 4, 4000)], room: 329, folded: false).shown[0].size == CGSize(width: 48, height: 120))
        #expect(ChatTiles([], room: 329, folded: false).height == 0)
    }

    @Test func aFoldedTurnKeepsItsPictures() {
        let all = [
            item(["id": "t1", "kind": "turn", "at": 2, "ms": 72000, "end": "done"]), looked("a", [(8, 8)]),
            looked("b", [(8, 8), (8, 8)], more: ["in": "a"]), item(["id": "w", "kind": "text", "at": 5, "turn": "t1", "text": "Last"]),
        ]
        func pictures(_ opened: Set<String>) -> [String]? {
            ChatFeed.rows(all, state: nil, opened: opened).lazy.compactMap { row -> [String]? in
                if case .turn(_, _, let pictures, _, _, _) = row { pictures.map(\.id) } else { nil }
            }.first
        }
        #expect(pictures([]) == ["0 a", "0 b", "1 b"])
        // Opened, each stands under its step.
        #expect(pictures(["t1"]) == [])
    }

    @Test func onePressOnThePicturesOfAFoldedTurnShowsThemAll() {
        let all = [
            item(["id": "t1", "kind": "turn", "at": 2, "ms": 72000, "end": "done"]),
            looked("a", [(8, 8)]), looked("b", [(8, 8)]), looked("c", [(8, 8)], more: ["in": "b"]), looked("f", []),
            item(["id": "m", "kind": "text", "at": 4, "turn": "t1", "text": "Now the rest"]),
            looked("d", [], more: ["at": 5]), looked("e", [], more: ["at": 6]),
            item(["id": "w", "kind": "text", "at": 7, "turn": "t1", "text": "Last"]),
        ]
        func shown(_ opened: Set<String>, _ shows: ChatShows = .hide) -> [String] {
            ChatFeed.rows(all, state: nil, opened: opened, shows: shows).flatMap { row -> [String] in
                if case .steps(_, _, let shown, _) = row { shown.map(\.id) } else { [] }
            }
        }
        func seen(_ item: ChatItem) -> Bool { !ChatPicture.of(item).isEmpty }
        #expect(shown([]) == [])
        // The turn alone leaves its steps in one folded line.
        #expect(shown(["t1"]) == [])
        // The press opens the lines that hold pictures, one inside a sub-agent's work too; the others stay folded.
        let opened = ChatFeed.open("t1", at: seen, all, state: nil, opened: [])
        #expect(opened == ["t1", "b", "fold-a"])
        #expect(shown(opened) == ["a", "b", "c", "f"])
        // Where every step shows, what was done before a word is a line all the same once the turn is over.
        #expect(ChatFeed.open("t1", at: seen, all, state: nil, opened: [], shows: .everything) == opened)
    }

    private static let png: Data = UIGraphicsImageRenderer(size: CGSize(width: 64, height: 48), format: {
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        return format
    }()).pngData { context in
        UIColor.systemTeal.setFill()
        context.fill(CGRect(x: 0, y: 0, width: 64, height: 48))
    }

    private func until(_ what: () -> Bool) async {
        for _ in 0..<500 where !what() { try? await Task.sleep(for: .milliseconds(4)) }
    }

    @Test func onesInSightComePartAfterPartAFewAtOnceTheLastSeenFirst() async {
        var asked: [(String, Int)] = []
        var open: [CheckedContinuation<ChatShelf.Part, Error>] = []
        let shelf = ChatShelf { picture, from in
            asked.append((picture.item, from))
            return try await withCheckedThrowingContinuation { open.append($0) }
        }
        for n in 0..<5 { shelf.want(picture(n)) }
        await until { asked.count == 3 }
        #expect(asked.map(\.0) == ["s0", "s1", "s2"])
        // One went out of sight: it stops at its next part, and the last seen goes first.
        shelf.leave(picture(1))
        let half = Self.png.count / 2
        open[1].resume(returning: (Self.png.prefix(half), Self.png.count, "image/png"))
        await until { asked.count == 4 }
        #expect(asked[3].0 == "s4")
        #expect(shelf.tiles.isEmpty)
        // Seen again, it goes on where it was.
        shelf.want(picture(1))
        open[0].resume(returning: (Self.png, Self.png.count, "image/png"))
        await until { asked.count == 5 }
        #expect((asked[4].0, asked[4].1) == ("s1", half))
        open[4].resume(returning: (Self.png.suffix(from: half), Self.png.count, "image/png"))
        await until { shelf.tiles.count == 2 }
        #expect(Set(shelf.tiles.keys) == ["0 s0", "0 s1"])
        let file = shelf.files["0 s1"]
        #expect(file?.lastPathComponent == "shot.png")
        #expect((try? Data(contentsOf: file!)) == Self.png)
        // One that is gone says why and is not asked for again.
        open[2].resume(throwing: ChatFailure.refused("The picture is no longer there."))
        await until { !shelf.lost.isEmpty }
        #expect(shelf.lost == ["0 s2": "The picture is no longer there."])
        let count = asked.count
        shelf.want(picture(2))
        #expect(asked.count == count)
        // Another conversation: all that was held goes, and what is still on its way counts for nothing.
        shelf.clear()
        #expect(shelf.tiles.isEmpty && shelf.files.isEmpty && shelf.lost.isEmpty)
        open[3].resume(returning: (Self.png, Self.png.count, "image/png"))
        try? await Task.sleep(for: .milliseconds(60))
        #expect(shelf.tiles.isEmpty)
        for one in open.dropFirst(5) { one.resume(throwing: CancellationError()) }
    }

    @Test func aHeavyOneComesOnceItIsPressed() async {
        var asked = 0
        let shelf = ChatShelf { _, _ in
            asked += 1
            return (Self.png, Self.png.count, "image/png")
        }
        let heavy = picture(0, bytes: ChatShelf.heavy + 1)
        shelf.want(heavy)
        #expect(shelf.waitsForPress(heavy))
        try? await Task.sleep(for: .milliseconds(40))
        #expect(asked == 0)
        shelf.want(heavy, large: true)
        await until { shelf.tiles.count == 1 }
        #expect(asked == 1 && !shelf.waitsForPress(heavy))
        // It stays while it is looked at, though its tile went out of sight.
        shelf.done()
    }
}
