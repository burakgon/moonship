import Foundation
import Testing

@testable import Moonship

/// What is asked for where one writes. The cases of names that go on past a blank are those of T3 Code's
/// `triggerContinuation.test.ts`, under the MIT License: see LICENSE-T3CODE.
@Suite struct FieldAsksTests {
    /// The words with the caret where "|" stands in them.
    private static func place(_ text: String) -> (words: String, caret: Int) {
        let at = text.utf16.firstIndex(of: UInt16(of: "|"))
        let words = text.replacing("|", with: "")
        return (words, at.map { text.utf16.distance(from: text.startIndex, to: $0) } ?? words.utf16.count)
    }

    /// What is asked for as each of these is written after the one before.
    private static func asked(
        _ texts: [String], names: FieldNames = FieldNames(), isLine: Bool = false,
        goesOn: (String) -> Bool = { _ in true }
    ) -> [String?] {
        var asking = FieldAsking()
        return texts.map { text in
            let (words, caret) = place(text)
            asking.follow(words, at: caret, isLine: isLine, names: names, goesOn: goesOn)
            return asking.now.map { "\($0.sort) \($0.typed)" }
        }
    }

    @Test func itIsAskedForWhereverTheCaretIs() {
        let cases: [(String, String?)] = [
            ("Fix @dr|", "name dr"), ("Fix @dr| now", "name dr"), ("Fix @dr|aw now", "name dr"), ("@|", "name "),
            ("Fix\n@src/d|", "name src/d"), ("See (@src/a|", "name src/a"), ("“@src|”", "name src"),
            ("Fix @dr |", nil), ("ada@work|", nil), ("Fix|", nil), ("|@dr", nil), ("@types/@x|", "name types/@x"),
            ("/rev|", "command rev"), ("/|", "command "), ("/|fix it", "command "), ("/usr/bin|", "command usr/bin"),
            ("/review |", nil), ("Use /rev|", "within rev"), ("Use (/rev|)", "within rev"), ("Use /|", "within "),
            ("\n/orbit:pl|", "within orbit:pl"),
            // What goes on behind the caret, and a path, are no names of a command.
            ("Use /rev|iew", nil), ("In /usr/b|", nil), ("a/b|", nil),
            // Nothing is named in code.
            ("```\n@media|", nil), ("```\nx\n```\n@me|", "name me"),
        ]
        for (text, asked) in cases { #expect(Self.asked([text]) == [asked], "\(text)") }
        #expect(
            Self.asked(["! ls /et|"], isLine: true) == [nil] && Self.asked(["! ls @sr|"], isLine: true) == ["name sr"])
        // Nothing is asked for while something is marked.
        var asking = FieldAsking()
        asking.follow("Fix @dr", at: nil, names: FieldNames()) { _ in true }
        #expect(asking.now == nil)
    }

    /// A ":" that begins a word asks for a skill once a letter follows: a face, a time and code are none.
    @Test func aSkillIsAskedForByAColon() {
        for (text, asked) in [
            ("Do :ti|", "skill ti"), (":ti|", "skill ti"), ("Do\n:orbit:pl|", "skill orbit:pl"), ("Do :|", nil), ("Well :)|", nil),
            ("a:ti|", nil), ("at 12:30|", nil), ("::ti|", nil), ("Do :ti|dy", nil), ("Do :ti |", nil), ("```\n:ti|", nil),
        ] as [(String, String?)] { #expect(Self.asked([text]) == [asked], "\(text)") }
        #expect(Self.asked(["! ls :a|"], isLine: true) == [nil])
        // Its words came while others were written before it.
        let ask = FieldAsk(sort: .skill, at: 3, typed: "tidy")
        #expect(ask.found(in: "Do :tidy") == ask && ask.found(in: "Now do :tidy it")?.at == 7)
        #expect(ask.found(in: "Do :tidying") == nil && ask.found(in: "Do it") == nil && ask.found(in: "") == nil)
        #expect(ask.put("Tidy it up.", in: "Do :tidy").applied(to: "Do :tidy") == "Do Tidy it up. ")
    }

    @Test func aNameGoesOnPastItsBlanksAsItIsWrittenAndTakenBack() {
        #expect(
            Self.asked(["See @Foreign", "See @Foreign ", "See @Foreign Sub", "See @Foreign ", "See @Foreign"]) == [
                "name Foreign", "name Foreign ", "name Foreign Sub", "name Foreign ", "name Foreign",
            ])
    }

    /// A new line, an address, the lines of a file, the bracket it began in, and a blank right after the "@".
    @Test func whatIsNoNameAnyMoreEndsIt() {
        for (before, after) in [
            (["@Foreign"], "@Foreign\n"), (["@alice", "@alice "], "@alice and bob@example.com"),
            (["@My", "@My File"], "@My File.ts:12"), (["@My", "@My File"], "@My File.ts:12-30"),
            (["(@My", "(@My "], "(@My File)"), (["@"], "@ "), (["@a"], "@a\tb"),
        ] {
            let asked = Self.asked(before + [after])
            #expect(asked.dropLast().allSatisfy { $0 != nil } && asked.last == .some(nil), "\(after)")
        }
        for (before, after) in [
            (["(@app/(home)", "(@app/(home) "], "(@app/(home) and"), (["@at", "@at 12"], "@at 12:"),
            (["@std::12"], "@std::12 a"),
        ] { #expect(Self.asked(before + [after]).last != .some(nil), "\(after)") }
    }

    /// An "@" that was left is not opened again by what is written behind it.
    @Test func itEndsAsTheCaretGoesAway() {
        #expect(Self.asked(["Check @Foreign| and more", "Check @Foreign and more|"]) == ["name Foreign", nil])
        #expect(Self.asked(["Check @Foreign", "Look @Foreign and"]) == ["name Foreign", nil])
        #expect(Self.asked(["Check @Foreign ", "Check @Foreign s"]) == [nil, nil])
    }

    /// Past a blank it is a name only while something is called so.
    @Test func itGoesOnOnlyWhileSomethingIsCalledSo() async {
        let files = await ChatFiles.of(["docs/My File.md", "src/mend_the_wind.rs", "My"])
        func asked(_ texts: [String]) -> [String?] {
            Self.asked(texts, names: FieldNames(files: files)) { files.any(with: $0) }
        }
        #expect(asked(["@docs/my", "@docs/my ", "@docs/my f"]) == ["name docs/my", "name docs/my ", "name docs/my f"])
        #expect(asked(["@\"my", "@\"my ", "@\"my f"]) == ["name \"my", "name \"my ", "name \"my f"])
        #expect(files.named("my f") == ["docs/My File.md"] && files.named("mend the").isEmpty)
        // It is over with the first word that nothing goes on from, and does not come back.
        #expect(
            asked(["@my x", "@m", "@my", "@my x", "@my x ", "@my x"]) == [
                nil, "name m", "name my", "name my x", nil, nil,
            ])
        #expect(asked(["@src", "@src is"]) == ["name src", nil])
        // The whole name of one with a blank behind it is that one.
        #expect(asked(["@My", "@My "]) == ["name My", nil])
    }

    @Test func aNameThatIsWholeIsNotAskedForAgain() async {
        let names = await FieldPiecesTests.names(["README.md", "src/a.rs", "my notes.md"])
        for (text, asked) in [
            ("@README.md|", "name README.md"), ("See @README.md| and", nil), ("See @READ|ME.md and", nil),
            ("See @READ| and", "name READ"), ("@\"my notes.md\"|", nil), ("/review|", "command review"),
            ("/review| it", nil), ("/rev|iew it", nil), ("Use /tidy|", "within tidy"), ("Use /tidy| now", nil),
        ] as [(String, String?)] { #expect(Self.asked([text], names: names) == [asked], "\(text)") }
    }

    @Test func whatIsChosenTakesThePlaceOfWhatWasWrittenForIt() {
        func put(_ text: String, _ chosen: String, from before: [String] = []) -> String? {
            var asking = FieldAsking()
            for text in before + [text] {
                let (words, caret) = Self.place(text)
                asking.follow(words, at: caret, names: FieldNames()) { _ in true }
            }
            let words = Self.place(text).words
            return asking.now.map { ask in
                let edit = ask.put(chosen, in: words)
                var all = Array(edit.applied(to: words).utf16)
                all.insert(UInt16(of: "|"), at: edit.caret)
                return all.words()
            }
        }
        for (text, chosen, now) in [
            ("Fix @dr|", "@src/draw.rs", "Fix @src/draw.rs |"),
            ("Fix @dr| now", "@src/draw.rs", "Fix @src/draw.rs |now"),
            // The rest of the word is of the name where that has it, and else another word.
            ("Fix @dr|aw.rs now", "@src/draw.rs", "Fix @src/draw.rs |now"),
            ("Fix @|parser is slow", "@src/a.rs", "Fix @src/a.rs |parser is slow"),
            ("/|fix it", "/plan", "/plan |fix it"), ("/pl|an fix it", "/plan", "/plan |fix it"),
            // No blank before what ends something.
            ("See (@a|), then", "@src/a.rs", "See (@src/a.rs|), then"),
            ("See @a|, then", "@src/a.rs", "See @src/a.rs|, then"),
            ("See @a|\nThen", "@src/a.rs", "See @src/a.rs |\nThen"),
            ("Look at @\"my|\"", "@\"my notes.md\"", "Look at @\"my notes.md\" |"),
            // A command that was done leaves no word, and one blank.
            ("Fix it /model| now", "", "Fix it |now"), ("Fix it /model|", "", "Fix it |"),
            ("Use /mo|\nnow", "", "Use |\nnow"),
            ("Mend it\n/mo| now", "", "Mend it\n|now"),
        ] { #expect(put(text, chosen) == now, "\(text)") }
        #expect(put("See @my no|", "@\"my notes.md\"", from: ["See @my", "See @my "]) == "See @\"my notes.md\" |")
    }

    @Test func aWordWhoseListWasClosedStaysAsItIsUntilItsSignIsWrittenAnew() {
        let shut = ShutWord(at: 4, words: "Use @media")
        #expect(shut.moved(to: "Use @media here")?.at == 4 && shut.moved(to: "Please use @media")?.at == 11)
        for words in ["Use media", "", "Use "] { #expect(shut.moved(to: words) == nil) }
        #expect(ShutWord(at: 3, words: "👍 @m").moved(to: "So 👍 @m")?.at == 6)
        var asking = FieldAsking()
        func now(_ words: String) -> String? {
            asking.follow(words, at: words.utf16.count, names: FieldNames()) { _ in true }
            return asking.now?.typed
        }
        #expect(now("Look at @ri") == "ri")
        asking.close(in: "Look at @ri")
        #expect(asking.now == nil && now("Look at @rin") == nil && now("Look at @ring to") == nil)
        #expect(now("Look at @ring to @ri") == "ri")
        #expect(now("Look at ") == nil && now("Look at @") == "")
    }

    @Test func theFilesThatAMessageNamesAreReadAsTheyAreWritten() {
        #expect(FieldNames.at("src/a.rs") == "@src/a.rs" && FieldNames.at("my notes.md") == "@\"my notes.md\"")
        #expect(
            FieldNames.named(in: "See @src/a.rs, @\"my notes.md\" (@c) or @ and ada@home, @\"open") == [
                "src/a.rs", "my notes.md", "c",
            ])
    }
}

/// How near a name is to what was typed. The cases are those of T3 Code's `searchRanking.test.ts`, under the MIT
/// License: see LICENSE-T3CODE.
@Suite struct NearestTests {
    private let plain = Nearest.Counts(same: 0, begins: 10, part: 20, inside: 30, inOrder: nil, parted: Set("-".utf16))

    private func score(_ name: String, _ typed: String, _ counts: Nearest.Counts) -> Int? {
        Nearest.score(NearWords(name), NearWords(typed), counts)
    }

    @Test func aPartThatBeginsSoIsNearerThanOneInsideAndIsFoundFurtherOn() throws {
        #expect(try #require(score("gh-fix-ci", "fix", plain)) < #require(score("highfixci", "fix", plain)))
        let begins = Nearest.Counts(same: 0, begins: 90, part: 20, inside: 30, inOrder: nil, parted: Set("-".utf16))
        #expect(score("prefix-pre", "pre", begins) == 90 + 7)
        #expect(score("aprefix-pre", "pre", plain) == 20 + 8 * 2 + 8)
    }

    @Test func lettersThatStandTogetherAreNearerThanLettersApart() throws {
        func apart(_ name: String) -> Int? { Nearest.inOrder(Array("gfc".utf16), in: Array(name.utf16)) }
        #expect(try #require(apart("ghfixci")) < #require(apart("github-fix-ci")))
        #expect(
            ["gh-fix-ci", "github", "agent-browser"].map { score($0, "gfc", Nearest.name) != nil } == [
                true, false, false,
            ])
    }

    @Test func aNameIsFoundHoweverItIsWritten() throws {
        #expect(score("résumé", "résumé", Nearest.name) == 0 && score("Résumé", "resume", Nearest.name) == 1)
        #expect(score("Ekran görüntüsü çek", "goruntu", Nearest.about) != nil)
        #expect(score("ÖZET ÇIKAR", "özet", Nearest.about) != nil && score("review", "REVİEW", Nearest.name) == 1)
        #expect(score("", "a", Nearest.name) == nil && score("a", "", Nearest.name) == nil)
    }
}
