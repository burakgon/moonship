import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What a server that the agent works with asks its person: a form with fields of every kind, a yes
/// or no, and a page to open. Only what stood before the person is sent, once, and as its kind is.
@MainActor @Suite(.serialized) struct ChatFormTests {
    private func card(_ fields: [[String: Any]], id: String = "q1", title: String = "Where should the report go?")
        -> [String: Any]
    {
        ["id": id, "kind": "ask", "state": "open", "of": "form", "title": title, "server": "orbit", "fields": fields]
    }

    private func page(_ url: String, id: String = "q1") -> [String: Any] {
        [
            "id": id, "kind": "ask", "state": "open", "of": "link", "title": "Sign in to orbit", "server": "orbit",
            "url": url,
        ]
    }

    private func form(_ fields: [String: Any]...) throws -> ChatForm {
        try #require(ChatItem(json: card(fields)).flatMap(ChatForm.init))
    }

    private func field(_ id: String, _ type: String, _ more: [String: Any] = [:]) -> [String: Any] {
        ["id": id, "name": id.uppercased(), "type": type].merging(more) { $1 }
    }

    private func choices(_ ids: String...) -> [[String: String]] { ids.map { ["id": $0, "name": "The " + $0] } }

    /// As the bytes on their way.
    private func sent(_ fill: ChatFormFill, _ form: ChatForm) throws -> String {
        String(
            decoding: try JSONSerialization.data(withJSONObject: fill.line(form), options: .sortedKeys), as: UTF8.self)
    }

    // MARK: The fields

    @Test func eachKindGoesAsWhatItIs() throws {
        let form = try form(
            field("t", "text", ["needed": true]), field("n", "number"), field("w", "whole"), field("y", "yes"),
            field("o", "one", ["choices": choices("a", "b")]), field("m", "many", ["choices": choices("x", "y", "z")]),
            field("d", "date"), field("c", "time"), field("e", "email"), field("u", "address"), field("q", "colour"))
        var fill = ChatFormFill(form)
        for (id, words) in [
            ("t", " The first week\n"), ("n", "2,5"), ("w", "3"), ("e", "ada@example.com"),
            ("u", "https://example.com/reports"),
        ] {
            fill[words: try #require(form.fields.first { $0.id == id })] = words
        }
        // One of a kind that is not known yet is words.
        #expect(form.fields[10].kind == .text)
        fill[words: form.fields[10]] = "blue"
        fill[picked: form.fields[3]] = ["true"]
        fill[picked: form.fields[4]] = ["b"]
        // They go in the form's order, whatever was pressed first.
        for choice in ["z", "y", "x", "y"] { fill.tick(form.fields[5], choice) }
        fill[picked: form.fields[6]] = ["2027-01-04"]
        fill[picked: form.fields[7]] = ["2027-01-04T09:30:00+03:00"]
        #expect(fill.fits(form))
        #expect(
            try sent(fill, form)
                == #"{"c":"2027-01-04T09:30:00+03:00","d":"2027-01-04","e":"ada@example.com","m":["x","z"],"n":2.5,"#
                + #""o":"b","q":"blue","t":"The first week","u":"https:\/\/example.com\/reports","w":3,"y":true}"#)
    }

    @Test func whatTheServerPutInIsSeenAndWhatWasLeftEmptyIsLeftOut() throws {
        let form = try form(
            field("t", "text", ["value": "Weekly"]), field("n", "whole", ["value": 2]),
            field("o", "one", ["value": "b", "choices": choices("a", "b")]),
            field("p", "one", ["value": "gone", "choices": choices("a")]), field("y", "yes", ["value": false]),
            field("z", "yes"), field("k", "yes", ["needed": true]), field("e", "email"),
            field("m", "many", ["choices": choices("a", "b"), "value": ["b", "gone"]]))
        var fill = ChatFormFill(form)
        #expect(fill[words: form.fields[0]] == "Weekly" && fill[words: form.fields[1]] == "2")
        #expect(fill.fits(form))
        // A choice that is not offered is not put in, and a switch nobody touched is an answer only
        // where one is needed.
        #expect(try sent(fill, form) == #"{"k":false,"m":["b"],"n":2,"o":"b","t":"Weekly","y":false}"#)
        fill[picked: form.fields[2]] = []
        fill[words: form.fields[0]] = "  "
        fill.tick(form.fields[8], "b")
        #expect(try sent(fill, form) == #"{"k":false,"n":2,"y":false}"#)
    }

    @Test func whatDoesNotFitIsSaid() throws {
        let form = try form(
            field("t", "text", ["needed": true, "least": 3, "most": 8]), field("n", "whole", ["min": 1, "max": 5]),
            field("e", "email"), field("u", "address"),
            field("m", "many", ["least": 2, "most": 2, "choices": choices("x", "y", "z")]), field("r", "number"),
            field("o", "one", ["needed": true, "choices": choices("a")]))
        var fill = ChatFormFill(form)
        #expect(!fill.fits(form) && fill.wrong(form.fields[0]) == .needed && fill.wrong(form.fields[6]) == .needed)
        // The others may stay empty.
        #expect(form.fields[1...5].allSatisfy { fill.wrong($0) == nil })
        let cases: [(Int, String, ChatFormWrong?)] = [
            (0, "ab", .short(3)), (0, "far too long", .long(8)), (0, "right", nil), (0, "  \n ", .needed),
            (1, "many", .noNumber), (1, "1.5", .notWhole), (1, "0", .under("1")), (1, "9", .over("5")),
            (1, "1,2,3", .noNumber), (1, "4", nil), (5, "0x1F", .noNumber), (5, "inf", .noNumber), (5, "1e3", nil),
            (5, "-2,5", nil), (2, "ada", .noEmail), (2, "ada@", .noEmail), (2, "ada@orbit", nil),
            (3, "orbit", .noAddress), (3, "orbit://notes", nil), (3, "http://orbit:8080", nil),
        ]
        for (at, words, wrong) in cases {
            fill[words: form.fields[at]] = words
            #expect(fill.wrong(form.fields[at]) == wrong, "\(words)")
        }
        fill.tick(form.fields[4], "x")
        #expect(fill.wrong(form.fields[4]) == .few(2))
        fill.tick(form.fields[4], "y")
        #expect(fill.wrong(form.fields[4]) == nil)
        fill.tick(form.fields[4], "z")
        #expect(fill.wrong(form.fields[4]) == .many(2))
    }

    /// "1,500" is fifteen hundred to one person, and one and a half to another: that is asked, and
    /// neither is sent for the other.
    @Test func aNumberThatCanBeReadTwoWaysIsAskedAbout() throws {
        let cases: [(String, String, ChatFormWrong?)] = [
            ("1,500", ".", .unclear("1500", "1.5")), ("1.500", ",", .unclear("1500", "1,5")),
            ("-10,000", ".", .unclear("-10000", "-10")), ("1.500", ".", nil), ("1,500", ",", nil),
            // No thousands are written so.
            ("0,125", ".", nil), ("1,50", ".", nil), ("1234,567", ".", nil), ("1500", ".", nil), ("2,5", ".", nil),
        ]
        for (words, part, wrong) in cases {
            #expect(ChatForm.unclear(words, whole: false, part: part) == wrong, "\(words)")
        }
        // A whole number has no parts, however they are written here.
        #expect(ChatForm.unclear("1.500", whole: true, part: ".") == .unclear("1500", nil))
        let form = try form(field("n", "whole"), field("r", "number", ["value": 1.125]))
        var fill = ChatFormFill(form)
        // What the server put in is as it means it.
        #expect(fill.fits(form))
        fill[words: form.fields[0]] = "10,000"
        #expect(fill.wrong(form.fields[0]) == .unclear("10000", nil) && !fill.fits(form))
        fill[words: form.fields[0]] = "10000"
        #expect(try sent(fill, form) == #"{"n":10000,"r":1.125}"#)
    }

    @Test func aDayAndADayWithATimeAreWrittenAsTheServerReadsThem() throws {
        let zone = try #require(TimeZone(secondsFromGMT: 3 * 3600))
        let day = Date(timeIntervalSince1970: 1_799_044_200)
        #expect(ChatFormDay.written(day, time: true, zone: zone) == "2027-01-04T09:30:00+03:00")
        #expect(ChatFormDay.written(day, time: false, zone: zone) == "2027-01-04")
        #expect(ChatFormDay.read("2027-01-04T09:30:00+03:00", time: true) == day)
        #expect(ChatFormDay.read("2027-01-04T06:30:00Z", time: true) == day)
        // The day it was, wherever the device is.
        let same = try #require(ChatFormDay.read("2027-01-04", time: false))
        #expect(ChatFormDay.written(same, time: false) == "2027-01-04")
        #expect(ChatFormDay.read("next week", time: true) == nil && ChatFormDay.read("", time: false) == nil)
    }

    // MARK: The card and its sheet

    @Test func aFormIsFilledInOnItsSheetAndGoesOnce() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let item = try await talk.ask(card([field("t", "text", ["needed": true]), field("y", "yes")]))
        let feed = talk.feed
        let form = try #require(ChatForm(item))
        // The field is for a message while it stands there.
        #expect(!feed.isForCard && feed.wanted == ChatFeed.asks(lines: feed.runsLines))
        try await talk.press("ask-fill")
        #expect(feed.sheet == .form("q1") && talk.asked("answer").isEmpty)
        try await talk.confirm()
        try await talk.until { talk.shows("form-wrong-t") }
        #expect(talk.label("form-wrong-t") == String(localized: "This is needed.") && !talk.shows("form-wrong-y"))
        feed.writing.forms[form.print, default: ChatFormFill(form)][words: form.fields[0]] = "Weekly"
        try await talk.until { !talk.shows("form-wrong-t") }
        // Refused, it stays open with all of it, and says why.
        talk.refuses["answer"] = "Title is too short."
        try await talk.confirm()
        try await talk.until { talk.shows("form-refused") }
        #expect(feed.sheet == .form("q1") && feed.filled(form)[words: form.fields[0]] == "Weekly")
        talk.refuses = [:]
        async let one = feed.send(form)
        async let two = feed.send(form)
        _ = await (one, two)
        #expect(talk.asked("answer").count == 2)
        #expect(talk.asked("answer").last?["form"] as? [String: String] == ["t": "Weekly"])
        try await talk.until { feed.sheet == nil && talk.asks.isEmpty }
        #expect(feed.writing.forms.isEmpty)
        let done = try #require(feed.items.first { $0.id == "q1" })
        #expect(
            ChatAsk.line(done, said: nil, me: "x", device: "iPhone").hasPrefix(
                String(localized: "Filled in") + ": Where should the report go?"))
        #expect(ChatAsk.sign(done) == "checkmark.circle")
    }

    @Test func whatWasFilledInIsKeptUntilTheFormIsOver() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let item = try await talk.ask(card([field("t", "text")]))
        let feed = talk.feed
        let form = try #require(ChatForm(item))
        feed.writing.forms[form.print] = ChatFormFill(form)
        feed.writing.forms[form.print]?[words: form.fields[0]] = "Weekly"
        // As the app starts anew.
        let chat = try #require(feed.writing.chat)
        #expect(ChatWriting(chat).forms[form.print]?[words: form.fields[0]] == "Weekly")
        // The same one is asked again under another id, as after its program started anew.
        let again = try await talk.ask(card([field("t", "text")], id: "q2"), over: "q1", now: "gone")
        #expect(feed.filled(try #require(ChatForm(again)))[words: form.fields[0]] == "Weekly")
        // Another one of that server's has nothing of it.
        let other = try #require(
            ChatItem(json: card([field("t", "text")], title: "And the next?")).flatMap(ChatForm.init))
        #expect(feed.filled(other)[words: other.fields[0]].isEmpty)
        // Taken back by the server, it is gone, and its sheet with it.
        feed.sheet = .form("q2")
        talk.withdraw("q2")
        try await talk.until { feed.sheet == nil }
        #expect(feed.writing.forms.isEmpty && ChatWriting(chat).forms.isEmpty)
    }

    @Test func withoutAFieldItIsAYesOrANo() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(card([]))
        #expect(talk.label("ask-fill") == String(localized: "Accept"))
        try await talk.press("ask-fill")
        try await talk.until { talk.asks.isEmpty }
        #expect(talk.feed.sheet == nil && (talk.asked("answer").first?["form"] as? [String: Any])?.isEmpty == true)
        _ = try await talk.ask(card([], id: "q2"))
        try await talk.press("ask-decline")
        try await talk.until { talk.asks.isEmpty }
        #expect(talk.asked("answer").count == 2 && talk.asked("answer").last?["choice"] as? String == "decline")
        let yes = try #require(talk.feed.items.first { $0.id == "q1" })
        let no = try #require(talk.feed.items.first { $0.id == "q2" })
        #expect(ChatAsk.sign(yes) == "checkmark.circle" && ChatAsk.sign(no) == "xmark.circle")
        #expect(ChatAsk.line(no, said: nil, me: "x", device: "iPhone").hasPrefix(String(localized: "Declined")))
    }

    // MARK: A page

    @Test func whereAPageLeadsStandsThereBeforeItIsOpened() throws {
        func link(_ url: String) throws -> ChatFormLink {
            try #require(ChatItem(json: page(url)).flatMap(ChatFormLink.init))
        }
        let one = try link("https://orbit.example:8443/authorize?state=1&scope=read%20all")
        #expect(
            one.host == "orbit.example:8443"
                && one.whole == "https://orbit.example:8443/authorize?state=1&scope=read%20all")
        // One that only looks like another shows as what it is.
        #expect(try link("https://\u{43E}rbit.example/").host == "xn--rbit-45d.example")
        // No page of the web, or an address that hides where it leads: there is nothing to open.
        let long = "https://orbit.example/" + String(repeating: "a", count: 9_000)
        for url in ["file:///etc/hosts", "javascript:alert(1)", "https://orbit.example@other.example/", long, ""] {
            #expect(try link(url).url == nil && link(url).host == nil, "\(url.prefix(24))")
        }
    }

    @Test func aPageIsOpenedHereAndTheAnswerSaysThatItWas() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(page("https://orbit.example/authorize"))
        #expect(!talk.shows("ask-page-done") && !talk.shows("ask-page-again"))
        try await talk.press("ask-page-open")
        // It is not asked where, and nothing is answered yet.
        let fleet = talk.fleet
        #expect(fleet.link?.here == true && fleet.link?.url.absoluteString == "https://orbit.example/authorize")
        #expect(talk.asked("answer").isEmpty)
        fleet.link = nil
        try await talk.press("ask-page-again")
        #expect(fleet.link?.here == true)
        fleet.link = nil
        // One signs in there for a while, and the app was ended meanwhile.
        talk.startAnew()
        try await talk.reach()
        try await talk.appear()
        try await talk.press("ask-page-done")
        try await talk.until { talk.asks.isEmpty && talk.feed.writing.pages.isEmpty }
        #expect(talk.asked("answer").map { $0["choice"] as? String } == ["done"])
        // What leads nowhere can only be declined.
        _ = try await talk.ask(page("file:///etc/hosts", id: "q2"))
        try await talk.until { talk.shows("ask-decline") }
        #expect(!talk.shows("ask-page-open"))
        try await talk.press("ask-decline")
        try await talk.until { talk.asks.isEmpty }
        #expect(talk.asked("answer").last?["choice"] as? String == "decline")
    }
}
