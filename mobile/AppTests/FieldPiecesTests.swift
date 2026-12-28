import Foundation
import Testing

@testable import Moonship

/// What of a field's words is drawn as one thing. The cases of the first half are the window's
/// (`app/talk/pills.rs`): a message names the same things wherever it is written.
@Suite struct FieldPiecesTests {
    static func names(_ paths: [String], folder: String = "/w/orbit") async -> FieldNames {
        FieldNames(
            files: await ChatFiles.of(paths), folder: folder,
            commands: ["/review": true, "/tidy": true, "/orbit:plan": true, "/clear": false])
    }

    static func part(_ text: String, _ at: Range<Int>) -> String {
        String(decoding: Array(text.utf16)[at], as: UTF16.self)
    }

    /// Each thing in `text`: its words, and what is drawn of them.
    static func named(_ names: FieldNames, _ text: String) -> [[String]] {
        names.pieces(in: text).map { [part(text, $0.at), part(text, $0.shown)] }
    }

    @Test func aFileThatIsThereIsToldWhereverItStandsInTheWords() async throws {
        let names = await Self.names([
            "README.md", "src/app/feed.rs", "src/app/talk/feed.rs", "my notes.md", "docs/a(1).md",
        ])
        #expect(
            Self.named(
                names,
                "See @README.md, (@src/app/) and @\"my notes.md\": ada@README.md, @ada, @src/ap/feed.rs, @docs/a(1).md."
            )
                == [
                    ["@README.md", "README.md"], ["@src/app/", "app/"], ["@\"my notes.md\"", "my notes.md"],
                    ["@docs/a(1).md", "a(1).md"],
                ])
        #expect(
            Self.named(names, "@src/app/feed.rs:12-30, @./README.md#L4 and @/w/orbit/README.md:7:2 or @src/app") == [
                ["@src/app/feed.rs:12-30", "feed.rs:12-30"], ["@./README.md#L4", "README.md#L4"],
                ["@/w/orbit/README.md:7:2", "README.md:7:2"], ["@src/app", "app"],
            ])
        // Two of one name say in which folder each is.
        #expect(
            Self.named(names, "@src/app/feed.rs as @src/app/talk/feed.rs:3 and @/w/orbit/src/app/feed.rs") == [
                ["@src/app/feed.rs", "app/feed.rs"], ["@src/app/talk/feed.rs:3", "talk/feed.rs:3"],
                ["@/w/orbit/src/app/feed.rs", "app/feed.rs"],
            ])
        #expect(names.pieces(in: "@src/app @src/app/feed.rs").map(\.sort) == [.folder, .file])
        #expect(FieldNames().pieces(in: "@README.md").isEmpty)
    }

    /// Another project of the same computer lies outside the folder: it is told by its whole path.
    @Test func aProjectThatLiesElsewhereIsToldByItsPath() async throws {
        var names = await Self.names(["README.md"])
        names.places = ["/w/notes", "/w/my box"]
        let text = "As in @/w/notes, @\"/w/my box\" and @/w/none"
        #expect(Self.named(names, text) == [["@/w/notes", "notes"], ["@\"/w/my box\"", "my box"]])
        #expect(names.pieces(in: text).map(\.sort) == [.folder, .folder])
        // Before the files were read a project is told all the same.
        #expect(FieldNames(places: ["/w/notes"]).pieces(in: "@/w/notes").count == 1)
    }

    /// The files and the commands of a chat are asked for only once a word begins as one of theirs does.
    @Test func whatMayNameSomethingIsToldByItsSign() {
        #expect(FieldNames.signs(in: "Look at the feed, a@b.c and a/b, 3 / 4 or @") == [])
        #expect(FieldNames.signs(in: "Look at @feed") == ["@"] && FieldNames.signs(in: "(/tidy)") == ["/"])
        #expect(FieldNames.signs(in: "/tidy\n@feed") == ["@", "/"])
        #expect(FieldNames.signs(in: "") == [] && FieldNames.signs(in: "@") == [])
    }

    @Test func nothingInCodeIsOne() async throws {
        let names = await Self.names(["README.md"])
        let text = "`@README.md` ``a ` @README.md`` @README.md ` @README.md\n```\n@README.md\n```\n@README.md"
        #expect(names.pieces(in: text).map(\.at.lowerBound) == [32, 45, 75])
        // One that is not closed goes on to the end.
        #expect(names.pieces(in: "@README.md\n~~~ rust\n@README.md\n```\n@README.md").count == 1)
    }

    @Test func aCommandIsToldAtTheBeginningAndASkillEverywhere() async throws {
        let names = await Self.names([])
        #expect(
            Self.named(names, "/review the change, then /review and /tidy. Then /orbit:plan!") == [
                ["/review", "review"], ["/review", "review"], ["/tidy", "tidy"], ["/orbit:plan", "orbit:plan"],
            ])
        #expect(Self.named(names, "/clear") == [["/clear", "clear"]])
        #expect(names.pieces(in: "/tidy/up and a/tidy or /tidying, /unknown, then /clear").isEmpty)
    }

    @Test func aConversationIsToldAsEveryClientWritesIt() throws {
        let here = "“Mend the parser” (moonship chat read claude:3f2a9c1e-7a10-4b8e-9b0e-0c5a4d1f2e33)"
        let there = "“Tidy up the feed” (moonship --on workbench chat read codex:0199aa)"
        let text = "“Said so”, as in \(here) and \(there)."
        #expect(Self.named(FieldNames(), text) == [[here, "Mend the parser"], [there, "Tidy up the feed"]])
        let pieces = FieldNames().pieces(in: text)
        #expect(pieces.map(\.sort) == [.talk("claude"), .talk("codex")])
        guard case .talk(let talk)? = FieldNames().opens(pieces[1], of: text) else {
            Issue.record("It opens nothing.")
            return
        }
        #expect(talk == FieldTalk(name: "Tidy up the feed", on: "workbench", agent: "codex", session: "0199aa"))
        #expect(talk.words == there)
        let blanks = FieldTalk(name: "Say “no”\n twice", on: "my box", agent: "pi", session: "a1")
        #expect(blanks.words == "“Say \"no\" twice” (moonship --on 'my box' chat read pi:a1)")
        let again = blanks.words
        #expect(
            FieldNames().opens(try #require(FieldNames().pieces(in: again).first), of: again)
                == .talk(
                    FieldTalk(name: "Say \"no\" twice", on: "my box", agent: "pi", session: "a1")))
        // A name as long as the message it was made of is cut.
        let long = FieldTalk(name: String(repeating: "word ", count: 40), on: nil, agent: "pi", session: "a1").words
        #expect(long.prefix { $0 != "”" }.count == 1 + 79 + 1)
        #expect(
            FieldNames().pieces(
                in: "“Mend” (moonship chat read claude) “Mend” (moonship chat send claude:1 “Mend” (see claude:1)"
            ).isEmpty)
    }

    @Test func aComputerAndAnAgentAreToldByHowTheyAreReached() {
        let text =
            "Try it on “workbench” (moonship --on workbench), “my box” (moonship --on 'my box') and with “Codex · Work” (moonship ask codex@work)."
        #expect(FieldNames().pieces(in: text).map(\.sort) == [.computer, .computer, .agent("codex")])
        #expect(Self.named(FieldNames(), text).map { $0[1] } == ["workbench", "my box", "Codex · Work"])
        #expect(
            FieldNames().pieces(
                in: "“a” (moonship close 3) “b” (moonship --on x close 3) “c” (moonship ask) “d” (moonship --on )"
            ).isEmpty)
    }

    @Test func aPressOpensTheFileAtItsLine() async throws {
        let names = await Self.names(["README.md", "src/app/feed.rs", "my notes.md"])
        func opens(_ text: String) -> FieldOpens? { names.pieces(in: text).first.flatMap { names.opens($0, of: text) } }
        #expect(opens("Look at @src/app/feed.rs:12-30") == .file(ChatLink(path: "src/app/feed.rs", line: 12)))
        #expect(opens("@/w/orbit/README.md#L4") == .file(ChatLink(path: "README.md", line: 4)))
        #expect(opens("@\"my notes.md\", then") == .file(ChatLink(path: "my notes.md")))
        #expect(opens("@src/app") == nil)
        #expect(opens("/tidy") == nil)
    }

    // MARK: As one thing

    @Test func whoeverTakesAPartOfOneTakesAllOfIt() async throws {
        let names = await Self.names(["src/feed.rs"])
        let text = "Look at @src/feed.rs now"
        let pieces = names.pieces(in: text)
        func without(_ at: Range<Int>, _ caret: Range<Int>?) -> [String] {
            let all = Array(text.utf16)
            let left = String(decoding: all[..<at.lowerBound] + all[at.upperBound...], as: UTF16.self)
            return pieces.whole(from: text, to: left, at: caret).map { [$0.words, String($0.caret)] } ?? []
        }
        let whole = ["Look at  now", "8"]
        // ⌫ behind it, ⌦ before it, a word of it, and a part that was marked with what stands beside it.
        #expect(without(19..<20, 20..<20) == whole)
        #expect(without(8..<9, 8..<8) == whole)
        #expect(without(18..<20, 20..<20) == whole)
        #expect(without(15..<22, 15..<22) == ["Look at ow", "8"])
        // Without a caret, by what is another.
        #expect(without(19..<20, nil) == whole)
        // Beside it nothing goes with it, and all of it goes as it was marked.
        #expect(without(20..<21, 21..<21) == [] && without(7..<8, 8..<8) == [] && without(8..<20, 8..<20) == [])
        // What is written in its place is what its person wrote.
        #expect(pieces.whole(from: text, to: text + "!", at: 24..<24) == nil)
    }

    @Test func aCaretGoesOverAllOfIt() async throws {
        let names = await Self.names(["src/feed.rs"])
        let pieces = names.pieces(in: "Look at @src/feed.rs now")
        func goes(_ from: Range<Int>?, _ to: Range<Int>) -> Range<Int> { pieces.outside(to, from: from) }
        // A step to the left from behind it, and to the right from before it.
        #expect(goes(20..<20, 19..<19) == 8..<8 && goes(8..<8, 9..<9) == 20..<20)
        // A press leads to the nearer end of what is seen of it.
        #expect(goes(nil, 10..<10) == 8..<8 && goes(nil, 19..<19) == 20..<20 && goes(3..<3, 13..<13) == 8..<8)
        #expect(goes(21..<21, 20..<20) == 20..<20 && goes(nil, 3..<3) == 3..<3)
        // What is marked has all of it, or nothing.
        #expect(goes(2..<8, 2..<9) == 2..<20 && goes(2..<20, 2..<19) == 2..<8)
        #expect(goes(20..<23, 19..<23) == 8..<23 && goes(8..<23, 9..<23) == 20..<23)
    }
}
