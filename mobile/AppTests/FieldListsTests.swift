import Foundation
import Testing

@testable import Moonship

/// What lists do under Return, case by case, as in the window (`app/multiline/lists_cases.rs`). T3 Code's
/// cases, under the MIT License (see LICENSE-T3CODE), and some more.
@Suite struct FieldListsTests {
    private func entered(_ text: String, _ at: Int? = nil) -> (words: String, caret: Int)? {
        FieldLists.goesOn(text, at: at ?? text.utf16.count).map { ($0.applied(to: text), $0.caret) }
    }
    private func place(_ words: String, in text: String) -> Int {
        text.range(of: words)!.lowerBound.utf16Offset(in: text)
    }

    @Test(arguments: [
        ("- foo", "- foo\n- "),
        ("  * foo", "  * foo\n  * "),
        // A task is still to be done.
        ("- [x] done", "- [x] done\n- [ ] "),
        ("-  [x] done", "-  [x] done\n- [ ] "),
        ("-  [ ] ", ""),
        // A box more than four columns in is code set in, and no task's.
        ("*\t\t[ ] ", "*\t\t[ ] \n* "),
        ("1.", nil),
        ("1.x", nil),
        ("09. nine", "09. nine\n10. "),
        ("1234567890. foo", nil),
        ("999999999. foo", "999999999. foo\n999999999. "),
        ("* * *", nil),
        ("Merhaba", nil),
        ("- Işık çok “güzel” 🌙", "- Işık çok “güzel” 🌙\n- "),
        ("", nil),
    ])
    func aReturnGoesOnWithTheNextSign(text: String, after: String?) {
        let found = entered(text)
        #expect(found?.words == after)
        if let after { #expect(found?.caret == after.utf16.count) }
    }

    @Test func aReturnDividesAnItemAndLeavesTheTickWithItsWords() throws {
        let divided = try #require(entered("1. foobar", 5))
        #expect(divided == ("1. fo\n2. obar", 9))
        let text = "1. [x] done\n2. next"
        let (after, caret) = try #require(entered(text, place("done", in: text)))
        #expect(after == "1. [ ] \n2. [x] done\n3. next" && caret == place("done", in: after))
        // Before its words, or in its sign, it divides nothing.
        #expect(entered("1. foobar", 2) == nil && entered("no item", 7) == nil)
    }

    @Test(arguments: [
        ("1. foo\n2. ", "1. foo\n"), ("- ", ""), ("1)\t", ""), ("- [ ] ", ""), ("* [ ] ", ""),
        ("1. [x] a\n2. [ ] ", "1. [x] a\n"),
    ])
    func aReturnOnAnEmptyItemLeavesTheList(text: String, after: String) {
        #expect(entered(text)?.words == after)
    }

    @Test func oneUnderAnotherGoesALevelOutForEach() {
        var text = "1. parent\n   1. child\n      1. "
        for after in ["1. parent\n   1. child\n   2. ", "1. parent\n   1. child\n2. ", "1. parent\n   1. child\n"] {
            text = entered(text)?.words ?? ""
            #expect(text == after)
        }
    }

    @Test(arguments: [
        ("1. Plan\n   1. First\n   2. \n   3. Third\n2. Next", "1. Plan\n   1. First\n2. \n   1. Third\n3. Next"),
        ("1. Plan\n   1) First\n   2) \n   3) Third", "1. Plan\n   1) First\n2. \n   1) Third"),
        (
            "9. Plan\n   1. First\n   2. \n   3. Third\n      - Deep",
            "9. Plan\n   1. First\n10. \n    1. Third\n       - Deep"
        ),
    ])
    func whatCameAfterAnEmptyItemThatGoesOutIsUnderItAndBeginsAtOne(text: String, after: String) {
        #expect(entered(text, place(" \n   3", in: text) + 1)?.words == after)
    }

    @Test func theNumbersAfterANewItemGoOnAsFarAsTheirListDoes() {
        for ends in ["", "1) other list"] {
            let text = "1. a\n2. b\n\(ends)\n3. untouched"
            #expect(entered(text, 4)?.words == "1. a\n2. \n3. b\n\(ends)\n3. untouched")
        }
        // What is under one goes along as its number gets a digit more.
        #expect(entered("8. a\n9. b\n   - c", 4)?.words == "8. a\n9. \n10. b\n    - c")
    }

    @Test func aListOfThousandsMakesNobodyWait() {
        let many = (1...5_000).map { "\($0). an item\n" }.joined()
        let began = ContinuousClock.now
        #expect(entered(many, "1. an item".utf16.count)?.words.hasSuffix("\n5001. an item\n") == true)
        #expect(.now - began < .seconds(2))
    }

    @Test func inABlockOfCodeALineIsSetInAsTheOneBefore() {
        let text = "Try:\n```yaml\nsteps:\n  - c\n```\n- a"
        #expect(entered(text, place("c\n", in: text) + 1)?.words == "Try:\n```yaml\nsteps:\n  - c\n  \n```\n- a")
        // One that is not set in is an ordinary Return.
        #expect(entered(text, place("steps:", in: text) + 6) == nil)
        #expect(entered(text)?.words == text + "\n- ")
        #expect(FieldLists.inCode("```\n", at: 4) && !FieldLists.inCode("```\na\n```\n", at: 10))
        // Ticks that end in their line are words.
        #expect(!FieldLists.inCode("```a``` b\n- c", at: 13))
        // Under the sign of an item, and it ends with that.
        #expect(FieldLists.inCode("- ```\n  a", at: 9) && !FieldLists.inCode("- ```\n  a\nb", at: 11))
    }

    /// What the field hears of a keyboard.
    @Test func onlyAReturnThatSomebodyWritesGoesOnWithIt() {
        func field(_ before: String, _ now: String, _ caret: Int? = nil) -> String {
            let edit = FieldLists.written(from: before, to: now, caret: caret ?? now.utf16.count)
            return edit.map { "\($0.applied(to: now))|\($0.caret)" } ?? "-"
        }
        #expect(field("- a", "- a\n") == "- a\n- |6")
        // Before the break of the next line.
        #expect(field("- a\n- b", "- a\n\n- b", 4) == "- a\n- \n- b|6")
        // With the word before it, mended by the keyboard.
        #expect(field("- teh", "- the\n") == "- the\n- |8")
        #expect(field("- ", "- \n") == "|0")
        #expect(field("1. a\n2. b", "1. a\n\n2. b", 5) == "1. a\n2. \n3. b|8")
        // A line that was pasted, one taken away and a caret that is moved are none.
        #expect(
            field("- a", "- a b\n") == "-" && field("- a\nb", "- a\n") == "-" && field("- a\n- b", "- a\n- b", 4) == "-"
        )
        #expect(field("a", "a\n") == "-")
    }
}
