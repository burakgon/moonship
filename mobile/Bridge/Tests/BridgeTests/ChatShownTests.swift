import Foundation
import Testing

@testable import MoonshipBridge

/// The pictures that stand in an answer, where it shows them.
@Suite struct ChatShownTests {
    private static func answer(_ text: String, _ pictures: [[String: Any]], kind: String = "text") throws -> ChatItem {
        try #require(ChatItem(json: ["id": "a", "kind": kind, "at": 1, "text": text, "pictures": pictures]))
    }

    private static func picture(_ name: String) -> [String: Any] {
        ["as": "shots/\(name)", "type": "image/png", "bytes": 900, "w": 800, "h": 600, "file": "/w/orbit/shots/\(name)"]
    }

    private static var before: [String: Any] { picture("before.png") }
    private static var after: [String: Any] { picture("after.png") }

    private static func shown(_ words: String, _ target: String, _ what: ShownPicture.Is) -> ShownPicture {
        ShownPicture(words: words, target: target, is: what)
    }

    @Test func oneAloneInItsParagraphStandsThere() throws {
        let item = try Self.answer("As it was:\n\n![The page before](shots/before.png)\n\nAnd now.", [Self.before])
        #expect(item.blocks == [
            .paragraph([MarkdownSpan("As it was:")]),
            .pictures([Self.shown("The page before", "shots/before.png", .there(0))]),
            .paragraph([MarkdownSpan("And now.")]),
        ])
        #expect(ShownPicture.numbers(in: item.blocks) == [0])
    }

    @Test func severalStandBesideEachOther() throws {
        let item = try Self.answer("![Before](shots/before.png) ![](shots/after.png)", [Self.before, Self.after])
        let both = [Self.shown("Before", "shots/before.png", .there(0)), Self.shown("", "shots/after.png", .there(1))]
        #expect(item.blocks == [.pictures(both)])
        // Each on a line of its own is the same paragraph, and with nothing between them they are two as well.
        #expect(try Self.answer("![Before](shots/before.png)\n![](shots/after.png)", [Self.before, Self.after]).blocks == [.pictures(both)])
        #expect(try Self.answer("![Before](shots/before.png)![](shots/after.png)", [Self.before, Self.after]).blocks == [.pictures(both)])
    }

    @Test func amongWordsItStaysALink() throws {
        let item = try Self.answer("See ![it](shots/before.png) there.\n\n| a |\n|---|\n| ![it](shots/before.png) |", [Self.before])
        #expect(ShownPicture.numbers(in: item.blocks).isEmpty)
        guard case .paragraph(let spans)? = item.blocks.first else {
            Issue.record("no paragraph")
            return
        }
        #expect(spans.map(\.link) == [nil, "shots/before.png", nil] && spans.map(\.picture) == [false, true, false])
        // A link to the same file is no picture.
        #expect(ChatMarkdown.blocks("[it](shots/before.png)") == [.paragraph([MarkdownSpan("it", link: "shots/before.png")])])
        // With one beside it of which nothing is known both stay what they are.
        let half = try Self.answer("![a](shots/before.png) ![b](shots/unknown.png)", [Self.before])
        #expect(half.blocks == ChatMarkdown.blocks(half.text))
    }

    /// Of one of the web stands where it is, and nothing has fetched it.
    @Test func oneOfTheWebIsNamedByWhereItIs() throws {
        let item = try Self.answer("![The map](https://maps.example.com/a/b.png?x=1)", [])
        let url = try #require(URL(string: "https://maps.example.com/a/b.png?x=1"))
        #expect(item.blocks == [.pictures([Self.shown("The map", url.absoluteString, .web(url))])])
        // Beside one of the computer, and with no word of how it is fetched.
        let both = try Self.answer("![a](shots/before.png) ![b](//example.com/b.png)", [Self.before])
        let other = try #require(URL(string: "https://example.com/b.png"))
        #expect(both.blocks == [.pictures([Self.shown("a", "shots/before.png", .there(0)), Self.shown("b", "//example.com/b.png", .web(other))])])
        // Its name is as the net has it, whatever letters it is written with.
        #expect(ShownPicture.web("https://bücher.Example/a.png").flatMap(ShownPicture.host) == "xn--bcher-kva.example")
        // What is said in the open, what has a name in it, and what is no address stays a link.
        for target in ["http://example.com/b.png", "https://ada:pass@example.com/b.png", "https:///b.png", "ftp://example.com/b.png", "data:image/png;base64,AA"] {
            #expect(ShownPicture.web(target) == nil, "\(target)")
        }
        // Only an answer shows them: not what a person sent, a thought or a plan.
        #expect(try Self.answer("![The map](https://example.com/a.png)", [], kind: "thought").blocks == ChatMarkdown.blocks("![The map](https://example.com/a.png)"))
    }

    @Test func itStandsInAListAndAQuoteToo() throws {
        let item = try Self.answer("- First\n\n  ![Before](shots/before.png)\n\n> ![After](shots/after.png)", [Self.before, Self.after])
        #expect(ShownPicture.numbers(in: item.blocks) == [0, 1])
    }

    @Test func oneThatIsNoneSaysWhy() throws {
        for (why, says) in [("gone", ShownPicture.Why.gone), ("large", .large), ("late", .late), ("kind", .kind), ("folder", .kind)] {
            let item = try Self.answer("![Shot](a.png)", [["as": "a.png", "why": why]])
            #expect(item.blocks == [.pictures([Self.shown("Shot", "a.png", .not(says))])], "\(why)")
        }
        // Nothing is said of it: it may be a program that knows nothing of these.
        #expect(try Self.answer("![Shot](a.png)", [["as": "a.png"]]).blocks == ChatMarkdown.blocks("![Shot](a.png)"))
        #expect(try Self.answer("![Shot](a.png)", []).blocks == ChatMarkdown.blocks("![Shot](a.png)"))
    }

    /// A program of before says which files an answer names, and not how each is written there.
    @Test func ofAnOlderProgramItGoesByItsFile() throws {
        let file: [String: Any] = ["type": "image/png", "bytes": 900, "w": 800, "h": 600, "file": "/Users/me/orbit/shots/before.png"]
        for target in ["shots/before.png", "./shots/before.png", "/Users/me/orbit/shots/before.png", "file:///Users/me/orbit/shots/before.png", "~/orbit/shots/before.png"] {
            #expect(ShownPicture.numbers(in: try Self.answer("![x](\(target))", [file]).blocks) == [0], "\(target)")
        }
        for target in ["before.png.old", "re.png", "/shots/before.png", "https://example.com/shots/before.png"] {
            #expect(ShownPicture.numbers(in: try Self.answer("![x](\(target))", [file]).blocks).isEmpty, "\(target)")
        }
    }

    /// What is no answer shows none, and one that is being written shows each once it is told.
    @Test func aPlanShowsNone() throws {
        var plan = try Self.answer("![x](shots/before.png)", [Self.before])
        plan.fields["plan"] = .bool(true)
        #expect(ShownPicture.numbers(in: plan.blocks).isEmpty)
    }
}
