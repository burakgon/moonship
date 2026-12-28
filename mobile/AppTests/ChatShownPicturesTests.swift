import Foundation
import MoonshipBridge
import SwiftUI
import Testing
import UIKit

@testable import Moonship

/// The pictures that an answer shows where they are written, those it names in other words, and those of the web.
@MainActor @Suite(.serialized) struct ChatShownPicturesTests {
    private static func png(_ width: CGFloat = 64, _ height: CGFloat = 48) -> Data {
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        return UIGraphicsImageRenderer(size: CGSize(width: width, height: height), format: format).pngData { context in
            UIColor.systemTeal.setFill()
            context.fill(CGRect(x: 0, y: 0, width: width, height: height))
        }
    }

    private static func picture(_ name: String, _ width: Int = 800, _ height: Int = 600, shown: Bool = true) -> [String: Any] {
        var one: [String: Any] = ["type": "image/png", "bytes": 900, "w": width, "h": height, "file": "/shop/shots/\(name)"]
        if shown { one["as"] = "shots/\(name)" }
        return one
    }

    private static func answer(_ text: String, _ pictures: [[String: Any]]) -> [String: Any] {
        ["id": "a", "kind": "text", "at": 2, "turn": "t", "text": text, "pictures": pictures]
    }

    /// As it is, no larger than its column, and never higher or wider than 480 points.
    @Test func oneIsAsLargeAsItIsAndNoLargerThanItsColumn() {
        func size(_ width: CGFloat, _ height: CGFloat, _ room: CGFloat = 361) -> CGSize {
            ChatShownPictures.size(CGSize(width: width, height: height), room: room)
        }
        #expect(size(120, 90) == CGSize(width: 120, height: 90))
        #expect(size(1600, 900) == CGSize(width: 361, height: 203))
        #expect(size(1600, 900, 600) == CGSize(width: 480, height: 270))
        // One of a phone is as high as it may be.
        #expect(size(1206, 2622) == CGSize(width: 221, height: 480))
        #expect(size(4, 4000) == CGSize(width: 16, height: 480))
    }

    /// An answer's own are read as sharp as they stand there, by the names of their files.
    @Test func anAnswersOwnAreReadAsLargeAsTheyStand() async throws {
        let item = try #require(ChatItem(json: Self.answer("![x](shots/wide.png)", [Self.picture("wide.png", 2000, 1000)])))
        let picture = try #require(ChatPicture.of(item).first)
        #expect(picture.name == "wide.png" && picture.isAnswers && picture.drawn == CGSize(width: 480, height: 240))
        let data = Self.png(2000, 1000)
        let shelf = ChatShelf { _, _ in (data, data.count, "image/png") }
        shelf.want(picture)
        for _ in 0..<500 where shelf.tiles.isEmpty { try await Task.sleep(for: .milliseconds(4)) }
        #expect(shelf.tiles[picture.id]?.size.width == 1440)
    }

    /// Of what was seen the ones seen longest ago go once they take too much of memory, and one that is seen again is
    /// not among those.
    @Test func whatIsSeenAgainStays() async throws {
        let data = Self.png(1440, 1440)
        let shelf = ChatShelf { _, _ in (data, data.count, "image/png") }
        func one(_ n: Int) -> ChatPicture {
            ChatPicture(item: "a\(n)", n: 0, name: "a.png", size: CGSize(width: 1440, height: 1440), bytes: 900, isAnswers: true)
        }
        for n in 0..<20 {
            shelf.want(one(n))
            for _ in 0..<500 where shelf.tiles[one(n).id] == nil { try await Task.sleep(for: .milliseconds(4)) }
            #expect(shelf.tiles[one(n).id] != nil)
            shelf.want(one(0))
        }
        #expect(shelf.tiles[one(0).id] != nil && shelf.tiles[one(1).id] == nil && (8...12).contains(shelf.tiles.count))
    }

    @Test func eachStandsWhereItIsWrittenAndThoseNamedInWordsUnderTheAnswer() async throws {
        let chat = try await ScriptedChat()
        defer { chat.end() }
        let data = Self.png(800, 600)
        chat.answers["picture"] = #""type":"image/png","bytes":\#(data.count),"data":"\#(data.base64EncodedString())""#
        let text = "As it was:\n\n![The page before](shots/before.png)\n\nAnd shots/after.png is new."
        chat.begin(with: [Self.answer(text, [Self.picture("before.png"), Self.picture("after.png", shown: false)])])
        try await chat.appear()
        try await chat.until { chat.reads(String(localized: "Picture, \("The page before")")) }
        let (over, one) = (try #require(chat.frame(saying: "As it was:")), try #require(chat.frame(saying: "The page before")))
        let under = try #require(chat.frame(saying: "is new."))
        #expect(over.maxY <= one.minY && one.maxY <= under.minY)
        // It stands large, and the other small below the words.
        let other = try #require(chat.frame(saying: String(localized: "Picture, \("after.png")")))
        #expect(one.width > 300 && other.minY >= under.maxY && other.height <= 120)
        // Each is asked for by its number, and a press shows it large.
        try await chat.until { Set(chat.asked("picture").compactMap { $0["n"] as? Int }) == [0, 1] }
        #expect(chat.asked("picture").allSatisfy { $0["id"] as? String == "a" })
        try await chat.press(label: String(localized: "Picture, \("The page before")"))
        #expect(chat.feed.looking?.n == 0)
        // What is marked or copied of it are its words as they were written.
        #expect(chat.feed.items.first { $0.id == "a" }?.copied == text)
    }

    @Test func oneThatIsNoneSaysWhyAndMayOpenAsAFile() async throws {
        let chat = try await ScriptedChat()
        defer { chat.end() }
        chat.begin(with: [
            Self.answer("![Old one](a.png)\n\n![Not one](b.svg)", [["as": "a.png", "why": "gone"], ["as": "b.svg", "why": "kind"]])
        ])
        try await chat.appear()
        try await chat.until { chat.reads("Old one") && chat.reads("Not one") }
        #expect(!chat.isButton("Old one") && chat.isButton("Not one"))
        #expect(chat.asked("picture").isEmpty)
    }

    /// One of the web says where it is, and nothing goes there before a press.
    @Test func oneOfTheWebWaitsForAPress() async throws {
        let chat = try await ScriptedChat()
        defer { chat.end() }
        chat.begin(with: [Self.answer("![The map](https://maps.invalid/a/map.png)", [])])
        try await chat.appear()
        try await chat.until { chat.shows("chat-show-picture") }
        #expect(chat.reads("maps.invalid") && chat.reads("The map"))
        let url = try #require(URL(string: "https://maps.invalid/a/map.png"))
        #expect(WebPictures.shared.here[url] == nil && !WebPictures.shared.loads.contains(url) && WebPictures.shared.lost[url] == nil)
        #expect(chat.asked("picture").isEmpty)
    }

    @Test func whatComesOfTheWebIsAPictureOrSaysWhyNot() async throws {
        let map = try #require(URL(string: "https://maps.invalid/a/map")), page = try #require(URL(string: "https://maps.invalid/page.png"))
        let large = try #require(URL(string: "https://maps.invalid/large.png")), none = try #require(URL(string: "https://maps.invalid/none.png"))
        let data = Self.png()
        let web = WebPictures { url in
            switch url {
            case map: data
            case page: Data("<html>".utf8)
            case large: throw WebPictureLine.Failure.large
            default: throw WebPictureLine.Failure.refused
            }
        }
        for one in [map, page, large, none] { web.load(one) }
        #expect(web.loads.count == 4)
        for _ in 0..<500 where !web.loads.isEmpty { try await Task.sleep(for: .milliseconds(4)) }
        let here = try #require(web.here[map])
        #expect(here.size == CGSize(width: 64, height: 48) && here.file.lastPathComponent == "map.png" && here.bytes == data.count)
        #expect(ChatPicture(map, here).id == map.absoluteString)
        #expect(
            [page, large, none].map { web.lost[$0] } == [
                String(localized: "This picture cannot be shown here."), String(localized: "This picture is too large to show."),
                String(localized: "This picture did not load."),
            ])
        // Asked for again it is asked for again; one that is here is not.
        web.load(none)
        #expect(web.loads == [none] && web.lost[none] == nil)
        web.load(map)
        #expect(web.loads == [none])
    }

    /// Its server may send one on, but never to where others read along or where a name is given.
    @Test func aServerOfTheWebLeadsNowhereElse() throws {
        func next(_ target: String) -> String? { WebPictureLine.next(URL(string: target))?.url?.absoluteString }
        #expect(next("https://cdn.example.com/b.png") == "https://cdn.example.com/b.png")
        for target in ["http://cdn.example.com/b.png", "https://ada:pass@example.com/b.png", "file:///etc/hosts"] { #expect(next(target) == nil) }
        let url = try #require(URL(string: "https://example.com/b.png"))
        func takes(_ status: Int, _ length: Int) -> WebPictureLine.Failure? {
            HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: ["Content-Length": String(length)]).flatMap(WebPictureLine.takes)
        }
        #expect(takes(200, 1000) == nil && takes(404, 1000) == .refused && takes(302, 0) == .refused && takes(200, WebPictureLine.most + 1) == .large)
    }
}
