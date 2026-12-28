import SwiftUI
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// What a step is opened to, where its chat was told no more than that there is such a thing.
@MainActor @Suite(.serialized) struct ChatStepInsideTests {
    private func value(_ object: Any) -> ChatValue { ChatItem(json: ["id": "x", "kind": "step", "v": object])!["v"]! }
    private func json(_ object: Any) -> String {
        String(decoding: (try? JSONSerialization.data(withJSONObject: object, options: .withoutEscapingSlashes)) ?? Data(), as: UTF8.self)
    }

    /// A turn at work with one step that is opened, in a chat in sight. `whole`: what its computer says of all of it.
    private func shows(_ step: [String: Any], whole: [String: Any]?, refuses why: String? = nil) async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.host.facts[5] = {
            var facts = Facts(id: 5)
            facts.folder = "/shop"
            return facts
        }()
        talk.working = true
        let step = ["id": "s", "kind": "step", "turn": "t", "state": "done"].merging(step) { $1 }
        talk.begin(with: [["id": "t", "kind": "turn", "began": 1], step])
        if let whole { talk.answers["item"] = #""item":"# + json(step.merging(whole) { $1 }) }
        if let why { talk.refuses["item"] = why } else if whole == nil { talk.holds = ["item"] }
        try await talk.reach()
        talk.feed.opened = ["s"]
        try await talk.appear()
        return talk
    }

    private static let source = (38...90).map { "    let line\($0) = \($0);" }.joined(separator: "\n") + "\n"

    @Test func aReadOpensToItsLinesWithTheirNumbers() async throws {
        let lines: [String: Any] = ["from": 38, "count": 53, "of": 612]
        let talk = try await shows(["verb": "read", "title": "Read", "what": "src/a.rs", "lines": lines], whole: ["read": Self.source])
        defer { talk.end() }
        try await talk.until { talk.reads("let line38 = 38;") }
        #expect(talk.asked("item").count == 1 && talk.isButton("src/a.rs"))
        #expect(talk.reads(String(localized: "Lines \("38")–\("90")")))
        // The first of them, and the others with a press.
        #expect(talk.reads("let line61 = 61;") && !talk.reads("let line62") && talk.reads(ChatAsk.moreLines(29)))
        try await talk.press("chat-more-lines-s")
        try await talk.until { talk.reads("let line90 = 90;") }
        #expect(!talk.shows("chat-more-lines-s") && talk.asked("item").count == 1)
        // Folded and opened again it is there at once.
        talk.feed.opened = []
        try await talk.until { !talk.shows("chat-read-s") }
        talk.feed.opened = ["s"]
        try await talk.until { talk.reads("let line38 = 38;") }
        #expect(talk.asked("item").count == 1)
    }

    @Test func whichLinesTheyAreIsSaidWhereItWasNotAllOfTheFile() {
        func part(_ lines: [String: Any]) -> String? { ChatInside.part(value(lines)) }
        #expect(part(["from": 1, "count": 80, "of": 80]) == nil && part(["from": 1, "count": 80]) == nil && part(["from": 1, "count": 0]) == nil)
        #expect(part(["from": 1, "count": 80, "of": 612]) == String(localized: "Lines \("1")–\("80")"))
        #expect(part(["from": 12, "count": 1]) == String(localized: "Line \("12")"))
        #expect(ChatInside.first(2, of: "a\nb\nc\n") == ("a\nb", 1) && ChatInside.first(3, of: "a\nb\nc\n") == ("a\nb\nc\n", 0))
        #expect(ChatInside.first(1, of: "") == ("", 0) && ChatInside.first(1, of: "a\nb") == ("a", 1))
        // Its rows know which line each of them is of.
        let long = (1...40).map { "w\($0)" }.joined(separator: " ")
        let part2 = ChatChangedRows.of("a\n\(long)\nb\n", first: 7, file: "a.rs", letters: 40, numbered: true).files[0].places[0].parts[0]
        #expect(part2.numbers.first == 7 && part2.numbers.last == 9 && part2.numbers.count { $0 == 8 } > 2)
    }

    @Test func aSearchOpensToItsPlacesByFile() async throws {
        let hits: [[String: Any]] = [
            ["path": "src/b.rs", "line": 9, "text": "\t  redirect(\"/login\")", "marks": [[3, 11]]],
            ["path": "src/a.rs", "line": 4, "text": "use redirect;", "marks": [[4, 12]]],
        ] + (10...14).map { ["path": "src/b.rs", "line": $0, "text": "again \($0)"] }
        let talk = try await shows(
            ["verb": "search", "title": "Searched", "what": "redirect", "found": ["files": 2, "hits": 20]], whole: ["hits": hits, "more": 13])
        defer { talk.end() }
        try await talk.until { talk.reads("redirect(\"/login\")") }
        // In the order they were found, three of each, and how many there are.
        #expect(talk.reads(String(localized: "\(6) matches")) && talk.reads("again 11") && !talk.reads("again 12") && talk.reads("use redirect;"))
        #expect(talk.reads(String(localized: "\(3) more matches")) && talk.reads(String(localized: "\(13) more")))
        try await talk.press("chat-found-more")
        try await talk.until { talk.reads("again 14") }
        // An older computer tells no such places: what it found stands as it was printed.
        #expect(!ChatInside.holds(ChatItem(json: ["id": "s", "kind": "step", "verb": "search", "state": "done", "out": "a.rs"])!))
    }

    @Test func theBlanksBeforeAFoundLineAreLeftOutAndWhatWasLookedForIsMarked() {
        func marked(_ text: String, _ marks: [[Int]]) -> [String] {
            let words = ChatFoundPlaces.words(text, value(marks).array ?? [])
            return words.runs.map { (words[$0.range].characters.map(String.init).joined(), $0.swiftUI.backgroundColor != nil) }
                .map { $0.1 ? "[\($0.0)]" : $0.0 }
        }
        #expect(marked("  let a = b;", [[6, 7], [10, 11]]) == ["let ", "[a]", " = ", "[b]", ";"])
        // By the units of UTF-16; what lies outside of the line, or over another, is left out.
        #expect(marked("👍 giriş", [[3, 8], [3, 5], [7, 90]]) == ["👍 ", "[giriş]"])
        #expect(marked("\tplain", []) == ["plain"] && marked("", []) == [])
        // Files alone are a list of them.
        let files = ChatFoundPlaces.files(value([["path": "a.rs"], ["path": "b/c.rs"], ["path": "a.rs"]]).array ?? [])
        #expect(files.map(\.path) == ["a.rs", "b/c.rs"] && files.allSatisfy(\.places.isEmpty))
    }

    @Test func aToolOpensToWhatItWasGivenAndWhatCameBack() async throws {
        let input: [String: Any] = ["url": "https://orbit.example/", "script": "one\ntwo", "deep": ["a": 1, "b": [true]], "none": NSNull(), "empty": ""]
        let talk = try await shows(
            ["verb": "tool", "title": "Used", "what": "browser · open", "input": true, "out": "Opened."], whole: ["input": input])
        defer { talk.end() }
        try await talk.until { talk.shows("chat-given-s") }
        for words in ["url: https://orbit.example/", #"deep: {"a":1,"b":[true]}"#, "none: null", #"empty: """#, "script: one\ntwo", "Opened."] {
            #expect(talk.reads(words), "\(words)")
        }
        // What is short comes first, and each by its name.
        #expect(ChatGivenValues.values(value(input)).map(\.name) == ["deep", "empty", "none", "url", "script"])
        #expect(ChatGivenValues.values(value("alone")) == [.init(name: "", words: "alone")])
        #expect(value(["a": String(repeating: "x", count: 70)]).json.contains("\n") && value(["b": 1, "a": 2.5]).json == #"{"a":2.5,"b":1}"#)
    }

    @Test func thePagesASearchLedToAreLinks() async throws {
        let links: [[String: Any]] = [
            ["title": "Sessions\n and cookies", "url": "https://www.orbit.example/docs/session"], ["title": "", "url": "https://orbit.example/b"],
            ["title": "Run me", "url": "vscode://open"],
        ]
        let pages = ChatFoundPages.pages(value(links).array ?? [])
        #expect(pages.map(\.title) == ["Sessions and cookies", "https://orbit.example/b"] && pages.map(\.host) == ["www.orbit.example", "orbit.example"])
        // Those that are told with it are there before the rest is.
        let talk = try await shows(["verb": "search", "title": "Searched the web", "what": "cookies", "links": links], whole: nil)
        defer { talk.end() }
        try await talk.until { talk.reads("Sessions and cookies") }
        #expect(!talk.reads("Run me"))
    }

    /// Gone from the agent's own record it says so. What a connection lost is asked for again over the next.
    @Test func whatDoesNotComeSaysWhy() async throws {
        let step: [String: Any] = ["verb": "read", "title": "Read", "what": "src/a.rs", "lines": ["from": 1, "count": 3]]
        let gone = try await shows(step, whole: nil, refuses: "It is not in the agent’s record any more.")
        defer { gone.end() }
        try await gone.until { gone.reads("It is not in the agent’s record any more.") }
        #expect(gone.asked("item").count == 1)
        let told = try await shows(step, whole: ["error": "It is not in the agent’s record any more."])
        defer { told.end() }
        try await told.until { told.reads("It is not in the agent’s record any more.") }
        let lost = try await shows(step, whole: nil)
        defer { lost.end() }
        try await lost.until { lost.asked("item").count == 1 }
        lost.holds = []
        lost.answers["item"] = #""item":"# + json(["id": "s", "kind": "step", "read": "a\nb\nc\n"])
        lost.lose()
        try await lost.until { !lost.feed.ready }
        try await lost.reach()
        try await lost.until { lost.reads("a\nb\nc") }
    }

    /// A command that printed nothing says so once it is opened, and not while it runs.
    @Test func aCommandWithoutOutputSaysSo() async throws {
        let talk = try await shows(["verb": "run", "title": "Ran", "what": "touch a"], whole: nil)
        defer { talk.end() }
        try await talk.until { talk.reads(String(localized: "No output.")) }
    }

    /// All of an output is copied: what is not here is fetched, and of a very long one it is the end, from a line on.
    @Test func allOfAnOutputIsCopied() async throws {
        #expect(ChatFeed.end(of: "one\ntwo\n\n") == ("one\ntwo", true) && ChatFeed.end(of: "\n") == ("", true))
        #expect(ChatFeed.end(of: "first\nsecond\nthird", most: 12) == ("third", false))
        #expect(ChatFeed.end(of: "first\nsecond\nthird", most: 13) == ("second\nthird", false))
        #expect(ChatFeed.end(of: "çığ", most: 3).words == "ğ")
        let talk = try await shows(["verb": "run", "title": "Ran", "what": "make", "out": "the end", "cut": 9_000], whole: ["out": "all of it\nthe end\n"])
        defer { talk.end() }
        let step = try #require(talk.feed.items.first { $0.id == "s" })
        talk.feed.copyOutput(of: step, after: "make")
        try await talk.until { talk.asked("item").count == 1 }
        // Where it does not come nothing is copied, and that is said.
        talk.refuses["item"] = "Gone."
        talk.feed.copyOutput(of: step)
        try await talk.until { talk.feed.problemWithSend != nil }
        #expect(step.prints && !ChatItem(json: ["id": "s", "kind": "step", "out": "\n"])!.prints)
    }
}
